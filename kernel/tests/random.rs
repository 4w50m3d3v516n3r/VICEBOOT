//! Random numbers (review N6, ADR 0028): the generator is seeded from the
//! CPU's RDSEED/RDRAND when CPUID reports them, its output looks random, it
//! re-seeds after 1 MiB, and the jitter fallback (QEMU's default CPU model
//! has neither instruction) gives different values each time.
//! `ktest-random-uefi` runs with QEMU's default CPU (jitter),
//! `ktest-random-rdrand-uefi` with `-cpu max` (RDSEED/RDRAND).

#![no_std]
#![no_main]
#![feature(custom_test_frameworks)]
#![test_runner(kernel::testing::run_tests)]
#![reexport_test_harness_main = "test_main"]

extern crate alloc;

use alloc::collections::BTreeSet;
use alloc::vec;
use core::arch::x86_64::__cpuid;

use kernel::kprintln;
use kernel::random::{self, Source};

kernel::test_entry!(test_main);

fn ones(b: &[u8]) -> u64 {
    b.iter().map(|x| x.count_ones() as u64).sum()
}

#[test_case]
fn seeded_from_the_best_source_the_cpu_has() {
    let _ = random::u64();
    let (source, _) = random::status().expect("not seeded after use");
    let rdseed = __cpuid(0).eax >= 7 && __cpuid(7).ebx & (1 << 18) != 0;
    let rdrand = __cpuid(1).ecx & (1 << 30) != 0;
    let want = if rdseed { Source::Rdseed } else if rdrand { Source::Rdrand } else { Source::Jitter };
    kprintln!("random: CPU has rdseed={rdseed} rdrand={rdrand}; source {}", source.name());
    assert_eq!(source, want);
}

#[test_case]
fn output_looks_random() {
    let mut v = vec![0u8; 64 * 1024];
    random::fill(&mut v);
    let n = v.len() as u64 * 8;
    let k = ones(&v);
    // 4 standard deviations of a fair coin.
    let sd = (n / 4).isqrt();
    assert!(k.abs_diff(n / 2) < 4 * sd, "{k} ones in {n} bits");
    let blocks: BTreeSet<u128> = v.chunks(16).map(|c| u128::from_le_bytes(c.try_into().unwrap())).collect();
    assert_eq!(blocks.len(), v.len() / 16, "a 16-byte block repeated");
    let mut w = vec![0u8; 64];
    random::fill(&mut w);
    assert_ne!(&w[..], &v[..64]);
    kprintln!("random: 64 KiB: {k} of {n} bits set, no repeated 16-byte block");
}

#[test_case]
fn reseeds_after_one_mib() {
    let (_, before) = random::status().unwrap_or((Source::Jitter, 0));
    let mut v = vec![0u8; 256 * 1024];
    for _ in 0..5 {
        random::fill(&mut v);
    }
    let (_, after) = random::status().unwrap();
    assert!(after > before, "no re-seed after 1.25 MiB ({before} -> {after})");
}

#[test_case]
fn jitter_fallback_differs_each_time() {
    let a = random::jitter_entropy();
    let b = random::jitter_entropy();
    assert_ne!(a, b);
    let k = ones(&a) + ones(&b);
    assert!((192..=320).contains(&k), "{k} of 512 bits set");
}
