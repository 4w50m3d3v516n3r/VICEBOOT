//! User processes (Phase 8, ADR 0017): static x86-64 Linux executables built
//! against musl run in ring 3 and talk to the kernel through a subset of the
//! Linux system-call interface (`sys`).
//!
//! One process at a time (VICE is one process), on the boot CPU, in the
//! lower half of the kernel's own address space. `run` loads, runs to the
//! end, and frees everything. stdout/stderr go to the kernel log and are
//! captured (tests compare them).

pub mod dev;
pub mod elf;
pub mod entry;
pub mod sock;
pub mod sys;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use spin::Mutex;

use crate::memory::PAGE;
use crate::memory::paging;

/// Top of the user stack, and its size (mapped up front).
pub const STACK_TOP: u64 = 0x7FFF_FFF0_0000;
pub const STACK_SIZE: u64 = 8 << 20;
/// Anonymous mmap region (grows up).
pub const MMAP_BASE: u64 = 0x1000_0000_0000;
pub const MMAP_END: u64 = 0x7000_0000_0000;
/// The brk heap may grow this far.
pub const BRK_MAX: u64 = 1 << 30;

/// How a process ended.
#[derive(Clone, Debug)]
pub struct Exit {
    /// The exit status (0-255), or 128 + signal number after a fault.
    pub code: i32,
    /// Set when the process was killed by a CPU exception in ring 3.
    pub fault: Option<String>,
    /// Everything written to stdout, and to stderr.
    pub output: String,
    pub errout: String,
}

pub(crate) struct Process {
    pub maps: Vec<(u64, u64)>,
    pub brk_start: u64,
    pub brk: u64,
    pub mmap_next: u64,
    pub fds: Vec<Option<sys::FdRef>>,
    pub cwd: String,
    pub output: Vec<u8>,
    pub errout: Vec<u8>,
    pub fault: Option<String>,
    pub fs_base: u64,
    /// The program's path (`readlink("/proc/self/exe")`).
    pub exe: String,
    /// The program image [start, end): for code addresses in crash reports.
    pub image: (u64, u64),
}

pub(crate) static PROC: Mutex<Option<Process>> = Mutex::new(None);

/// Builds the initial stack (System V x86-64 ABI §3.4.1) at the top of the
/// mapped stack. Returns the stack pointer for the entry point.
fn initial_stack(args: &[&str], env: &[&str], l: &elf::Loaded) -> u64 {
    let mut sp = STACK_TOP;
    let mut push_bytes = |b: &[u8]| -> u64 {
        sp -= b.len() as u64;
        // SAFETY: inside the mapped user stack.
        unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), sp as *mut u8, b.len()) };
        sp
    };
    let mut strs = |v: &[&str]| -> Vec<u64> {
        v.iter()
            .map(|s| {
                let mut b = s.as_bytes().to_vec();
                b.push(0);
                push_bytes(&b)
            })
            .collect()
    };
    let argv = strs(args);
    let envp = strs(env);
    // AT_RANDOM: 16 bytes for the stack protector / pointer guard.
    let r = crate::time::rdtsc();
    let mut rnd = [0u8; 16];
    rnd[..8].copy_from_slice(&r.to_le_bytes());
    rnd[8..].copy_from_slice(&(r.rotate_left(29) ^ 0x5649_4345_424F_4F54).to_le_bytes());
    let random = push_bytes(&rnd);
    let platform = push_bytes(b"x86_64\0");
    let mut words: Vec<u64> = vec![args.len() as u64];
    words.extend(&argv);
    words.push(0);
    words.extend(&envp);
    words.push(0);
    let aux: [(u64, u64); 13] = [
        (3, l.phdr),   // AT_PHDR
        (4, l.phent),  // AT_PHENT
        (5, l.phnum),  // AT_PHNUM
        (6, PAGE),     // AT_PAGESZ
        (9, l.entry),  // AT_ENTRY
        (11, 0),       // AT_UID
        (12, 0),       // AT_EUID
        (13, 0),       // AT_GID
        (14, 0),       // AT_EGID
        (17, 100),     // AT_CLKTCK
        (23, 0),       // AT_SECURE
        (25, random),  // AT_RANDOM
        (15, platform), // AT_PLATFORM
    ];
    for (k, v) in aux {
        words.push(k);
        words.push(v);
    }
    words.push(0); // AT_NULL
    words.push(0);
    // rsp must be 16-byte aligned at the entry point, pointing at argc.
    let mut top = (sp - 8 * words.len() as u64) & !0xF;
    let start = top;
    for w in words {
        // SAFETY: inside the mapped user stack.
        unsafe { (top as *mut u64).write(w) };
        top += 8;
    }
    start
}

fn unmap_all(p: &Process) {
    for &(a, n) in &p.maps {
        paging::unmap_user(a, n);
    }
}

/// Runs the static executable at `path` with `args` (args[0] is the program
/// name) and environment `env` until it exits. Only one process at a time.
/// When the latest program was started (ns since the kernel started; boot-time report).
pub static STARTED_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

pub fn run(path: &str, args: &[&str], env: &[&str]) -> Result<Exit, String> {
    STARTED_NS.store(crate::time::now_ns(), core::sync::atomic::Ordering::Relaxed);
    // Frame statistics (first frame, count) are per program.
    dev::reset_frame_stats();
    let data = crate::fs::read(path).map_err(|e| alloc::format!("{path}: {e:?}"))?;
    if PROC.lock().is_some() {
        return Err("a process is already running".into());
    }
    let l = elf::load(&data)?;
    drop(data);
    let mut maps = l.maps.clone();
    let stack_pages = STACK_SIZE / PAGE;
    if let Err(e) = paging::map_user(STACK_TOP - STACK_SIZE, stack_pages, true, false) {
        paging::unmap_user(STACK_TOP - STACK_SIZE, stack_pages);
        for &(a, n) in &maps {
            paging::unmap_user(a, n);
        }
        return Err(alloc::format!("user stack: {e}"));
    }
    maps.push((STACK_TOP - STACK_SIZE, stack_pages));
    let rsp = initial_stack(args, env, &l);
    *PROC.lock() = Some(Process {
        maps,
        brk_start: l.end,
        brk: l.end,
        mmap_next: MMAP_BASE,
        fds: (0..3u8).map(|i| Some(alloc::sync::Arc::new(Mutex::new(sys::Fd::Console(i))))).collect(),
        cwd: String::from("/"),
        output: Vec::new(),
        errout: Vec::new(),
        fault: None,
        fs_base: 0,
        exe: String::from(path),
        image: (l.maps.iter().map(|m| m.0).min().unwrap_or(0), l.end),
    });
    entry::init_cpu();
    let code = entry::enter(l.entry, rsp);
    // SAFETY: back in the kernel; user code no longer runs. Reset FS for the kernel.
    unsafe { x86_64::registers::model_specific::Msr::new(entry::IA32_FS_BASE).write(0) };
    let mut p = PROC.lock().take().expect("process state");
    p.fds.clear(); // closes files and sockets
    sock::drop_lingering();
    unmap_all(&p);
    Ok(Exit {
        code: code as i32,
        fault: p.fault,
        output: String::from_utf8_lossy(&p.output).into_owned(),
        errout: String::from_utf8_lossy(&p.errout).into_owned(),
    })
}

/// A CPU exception in ring 3: end the process (called by the exception handlers).
pub fn kill_on_fault(frame: &mut x86_64::structures::idt::InterruptStackFrame, what: &str, signal: i64) {
    let rip = frame.instruction_pointer.as_u64();
    let mut msg = alloc::format!("{what} at {rip:#x}");
    if let Some(mut g) = PROC.try_lock()
        && let Some(p) = g.as_mut()
    {
        // Return addresses (and other words) on the stack that point into the
        // program: `addr2line -f -i -e x64sc <addresses>` on the unstripped
        // build gives the call chain (the program has no frame pointers).
        let rsp = frame.stack_pointer.as_u64();
        let (lo, hi) = p.image;
        let mut found = alloc::vec::Vec::new();
        if rsp >= STACK_TOP - STACK_SIZE && rsp < STACK_TOP {
            let words = ((STACK_TOP - rsp) / 8).min(4096);
            if let Ok(b) = sys::ubuf(rsp & !7, words * 8) {
                for w in b.chunks_exact(8) {
                    let v = u64::from_le_bytes(w.try_into().unwrap());
                    if v >= lo && v < hi && !found.contains(&v) {
                        found.push(v);
                        if found.len() == 24 {
                            break;
                        }
                    }
                }
            }
        }
        if !found.is_empty() {
            let list: alloc::vec::Vec<String> = found.iter().map(|a| alloc::format!("{a:#x}")).collect();
            msg = alloc::format!("{msg}\nprogram addresses on the stack (newest first): {}", list.join(" "));
        }
        crate::kprintln!("user: process killed: {msg}");
        p.fault = Some(msg);
    } else {
        crate::kprintln!("user: process killed: {msg}");
    }
    entry::fault(frame, 128 + signal);
}

/// Is a process running right now?
pub fn running() -> bool {
    PROC.try_lock().is_none_or(|g| g.is_some())
}
