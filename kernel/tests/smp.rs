//! Multiprocessor tests (ADR 0009): every CPU online, each with its own
//! identity, stacks and timer; shared allocators correct under real concurrency.

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::vec::Vec;

use kernel::memory::{heap, hhdm, phys, stack};
use kernel::{acpi, apic, boot, cpu, gdt, kprintln, percpu, smp, time};
use x86_64::registers::model_specific::Msr;

kernel::test_entry!(test_main);

#[test_case]
fn every_cpu_is_online() {
    let n = percpu::count();
    kprintln!("smp: {n} CPUs, {} online", percpu::online_count());
    assert_eq!(percpu::online_count(), n);
    assert_eq!(n, boot::info().cpus.len().max(1), "Limine reported a different CPU count");
    let madt = acpi::info().unwrap().cpus.iter().filter(|c| c.enabled).count();
    assert_eq!(n, madt, "MADT lists {madt} enabled CPUs");
    let resends = smp::IPI_RESENDS.load(core::sync::atomic::Ordering::Relaxed);
    kprintln!("smp: wake-up IPIs re-sent: {resends}");
    if !cpu::timers_are_coarse() {
        assert_eq!(resends, 0, "wake-up IPIs had to be re-sent (lost IPIs?)");
    }
}

#[test_case]
fn each_cpu_has_its_own_identity_stack_and_tables() {
    let n = percpu::count();
    let mut seen: Vec<(usize, u32, u64, u64)> = Vec::new();
    for i in 0..n {
        let r = smp::run_on(i, || {
            let rsp: u64;
            let tr: u16;
            // SAFETY: reads RSP and the task register only.
            unsafe {
                core::arch::asm!("mov {}, rsp", out(reg) rsp);
                core::arch::asm!("str {0:x}", out(reg) tr);
            }
            // SAFETY: IA32_GS_BASE.
            let gs = unsafe { Msr::new(0xC000_0101).read() };
            let p = percpu::current();
            (p.index, p.apic_id, apic::id(), gs, rsp, tr, gdt::ist_top(gdt::IST_DOUBLE_FAULT))
        });
        let (index, pc_apic, hw_apic, gs, rsp, tr, ist) = r;
        assert_eq!(index, i, "CPU {i} thinks it is CPU {index}");
        assert_eq!(pc_apic, hw_apic, "CPU {i}: per-CPU APIC ID {pc_apic} vs hardware {hw_apic}");
        assert_eq!(tr, gdt::selectors().tss.0);
        assert!(stack::containing(rsp).is_some(), "CPU {i} runs on rsp {rsp:#x}, not a kernel stack");
        assert!(stack::containing(ist - 8).is_some(), "CPU {i}: #DF IST stack is not a guarded kernel stack");
        let stack_of = stack::containing(rsp).unwrap().0;
        for &(j, a, g, s) in &seen {
            assert_ne!(a, hw_apic, "CPUs {j} and {i} share APIC ID");
            assert_ne!(g, gs, "CPUs {j} and {i} share per-CPU data");
            assert_ne!(s, stack_of, "CPUs {j} and {i} share a stack");
        }
        seen.push((i, hw_apic, gs, stack_of));
    }
}

#[test_case]
fn every_cpu_takes_its_own_timer_interrupts() {
    // Measure each window with three clocks: APIC ticks, now_ns and the raw TSC
    // (constant rate under KVM even without the invariant flag), so a disagreement
    // shows which one is off.
    let _ = kernel::net::take_longest_poll_us();
    let raw = smp::parallel(|_| {
        let (t0, n0, c0) = (apic::timer_ticks(), time::now_ns(), time::rdtsc());
        time::busy_wait_us(100_000);
        (apic::timer_ticks() - t0, (time::now_ns() - n0) / 1000, (time::rdtsc() - c0) * 1000 / time::tsc_hz().max(1))
    });
    // The network is polled in the I/O CPU's tick (review M1): its longest
    // poll in the window shows whether a poll outlasted a tick.
    kprintln!("smp: per CPU (ticks, now_ns us, tsc ms): {raw:?}; network on CPU {}, longest poll {} us", kernel::net::io_cpu(), kernel::net::take_longest_poll_us());
    // Per 100 ms of time that actually passed on this CPU.
    let ticks: Vec<u64> = raw.iter().map(|&(t, us, _)| t * 100_000 / us.max(1)).collect();
    kprintln!("smp: timer ticks per CPU in 100 ms: {ticks:?}");
    for (i, &t) in ticks.iter().enumerate() {
        if cpu::timers_are_coarse() {
            assert!(t > 0, "CPU {i} got no timer interrupt in 100 ms");
        } else {
            assert!((85..=115).contains(&t), "CPU {i}: {t} ticks in 100 ms");
        }
    }
}

/// Every CPU reads the clock at the same time: per CPU it must be monotonic and
/// never jump (a race in the narrow-counter extension once made it jump 20 min).
#[test_case]
fn clock_is_monotonic_and_jump_free_on_all_cpus_at_once() {
    let worst = smp::parallel(|_| {
        let mut last = time::now_ns();
        let mut biggest = 0u64;
        for _ in 0..50_000 {
            let n = time::now_ns();
            assert!(n >= last, "clock went back by {} ns", last - n);
            biggest = biggest.max(n - last);
            last = n;
        }
        biggest
    });
    kprintln!("smp: largest step between two clock reads per CPU (us): {:?}", worst.iter().map(|n| n / 1000).collect::<Vec<_>>());
    for (i, &w) in worst.iter().enumerate() {
        // Generous: a host may deschedule a vCPU for a while, but never for a minute.
        assert!(w < 1_000_000_000, "CPU {i}: clock jumped {w} ns between two reads");
    }
}

/// xorshift for reproducible, CPU-specific sizes.
fn next(x: &mut u64) -> u64 {
    *x ^= *x << 13;
    *x ^= *x >> 7;
    *x ^= *x << 17;
    *x
}

#[test_case]
fn heap_is_correct_under_concurrent_use() {
    // The heap total is compared before and after: the network stack must not
    // allocate in between, so wait until DHCP has its lease (it once arrived in
    // the middle of this test, 28 KiB "leaked").
    let until = time::now_ns() + 10_000_000_000;
    while kernel::net::stack::config().is_some_and(|c| c.address.is_none()) && time::now_ns() < until {
        cpu::idle();
    }
    let used_before = heap::stats().1;
    let sums = smp::parallel(|cpu| {
        let mut rng = 0x9E37_79B9_7F4A_7C15u64 ^ (cpu as u64 + 1) * 0x1000_0001;
        let mut live: Vec<Vec<u8>> = Vec::new();
        let mut checked = 0u64;
        for round in 0..20_000u64 {
            let size = (next(&mut rng) % 3000 + 1) as usize;
            let tag = (cpu as u8) ^ (round as u8);
            live.push(alloc::vec![tag; size]);
            if live.len() > 64 {
                let v = live.swap_remove((next(&mut rng) % 64) as usize);
                let t = v[0];
                assert!(v.iter().all(|&b| b == t), "CPU {cpu}: heap block corrupted");
                checked += v.len() as u64;
            }
        }
        for v in &live {
            assert!(v.iter().all(|&b| b == v[0]), "CPU {cpu}: heap block corrupted");
        }
        checked
    });
    kprintln!("smp: heap stress verified {} bytes on {} CPUs", sums.iter().sum::<u64>(), sums.len());
    drop(sums);
    assert_eq!(heap::stats().1, used_before, "heap leaked under concurrency");
}

#[test_case]
fn frame_allocator_hands_out_unique_frames_concurrently() {
    let free_before = phys::stats().1;
    let lists = smp::parallel(|cpu| {
        let mut v = Vec::with_capacity(2000);
        for _ in 0..2000 {
            let f = phys::alloc().expect("out of frames");
            // SAFETY: freshly allocated frame, HHDM-mapped.
            unsafe { ((f + hhdm()) as *mut u64).write_volatile(cpu as u64 + 0xC64) };
            v.push(f);
        }
        v
    });
    let mut all: Vec<(u64, usize)> = Vec::new();
    for (cpu, l) in lists.iter().enumerate() {
        for &f in l {
            // Still holds what its owner wrote: nobody else got this frame.
            // SAFETY: frame owned by the test, HHDM-mapped.
            let v = unsafe { ((f + hhdm()) as *const u64).read_volatile() };
            assert_eq!(v, cpu as u64 + 0xC64, "frame {f:#x} was overwritten by another CPU");
            all.push((f, cpu));
        }
    }
    let n = all.len();
    all.sort_unstable();
    all.dedup_by_key(|x| x.0);
    assert_eq!(all.len(), n, "a frame was handed out twice");
    for (f, _) in all {
        phys::free(f);
    }
    assert_eq!(phys::stats().1, free_before);
}
