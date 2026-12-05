//! Random numbers for `getrandom` and the network stack (review N6, ADR
//! 0028). A ChaCha20 generator with fast key erasure (`shared/chacha`),
//! seeded from the CPU: RDSEED, else RDRAND (both checked with CPUID, with
//! retries), else TSC jitter (weak, above all in a VM; logged as such).
//! Re-seeded every 60 s and every 1 MiB of output. TSC and clock are mixed
//! in as well, never as the only source when the CPU has one.

use core::arch::x86_64::__cpuid;

use chacha::Rng;
use spin::Mutex;

use crate::{kprintln, time};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Rdseed,
    Rdrand,
    /// Only timing jitter: no hardware generator.
    Jitter,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Rdseed => "rdseed",
            Source::Rdrand => "rdrand",
            Source::Jitter => "tsc-jitter",
        }
    }
}

const RESEED_NS: u64 = 60_000_000_000;
const RESEED_BYTES: u64 = 1 << 20;

struct State {
    rng: Rng,
    source: Source,
    since_bytes: u64,
    seeded_ns: u64,
    reseeds: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn has_rdseed() -> bool {
    __cpuid(0).eax >= 7 && __cpuid(7).ebx & (1 << 18) != 0
}

fn has_rdrand() -> bool {
    __cpuid(1).ecx & (1 << 30) != 0
}

/// One RDSEED word; `None` after many failures (the entropy source is
/// drained; Intel suggests retrying with a pause).
fn rdseed() -> Option<u64> {
    for _ in 0..1000 {
        let (v, ok): (u64, u8);
        // SAFETY: only called when CPUID reports RDSEED.
        unsafe { core::arch::asm!("rdseed {v}", "setc {ok}", v = out(reg) v, ok = out(reg_byte) ok, options(nomem, nostack)) };
        if ok != 0 {
            return Some(v);
        }
        core::hint::spin_loop();
    }
    None
}

/// One RDRAND word; Intel's guidance is 10 retries.
fn rdrand() -> Option<u64> {
    for _ in 0..10 {
        let (v, ok): (u64, u8);
        // SAFETY: only called when CPUID reports RDRAND.
        unsafe { core::arch::asm!("rdrand {v}", "setc {ok}", v = out(reg) v, ok = out(reg_byte) ok, options(nomem, nostack)) };
        if ok != 0 {
            return Some(v);
        }
    }
    None
}

/// 32 bytes from timing jitter: TSC deltas around memory accesses and a
/// varying amount of work, folded through ChaCha20. Weak, but better than
/// one TSC value; only used without RDSEED/RDRAND.
pub fn jitter_entropy() -> [u8; 32] {
    let mut pool = [0u32; 8];
    let mut scratch = [0u8; 4096];
    let mut last = time::rdtsc();
    for i in 0..2048usize {
        let idx = (last as usize ^ i.wrapping_mul(2654435761)) % scratch.len();
        scratch[idx] = scratch[idx].wrapping_add(last as u8);
        for _ in 0..(last & 7) {
            core::hint::spin_loop();
        }
        let now = time::rdtsc();
        let d = now.wrapping_sub(last);
        last = now;
        let w = i % 8;
        pool[w] = pool[w].rotate_left(5) ^ (d as u32) ^ ((d >> 32) as u32) ^ scratch[idx] as u32;
        if w == 7 {
            pool = chacha_words(&chacha::block(&pool, i as u32, &[0; 3]));
        }
    }
    let b = chacha::block(&pool, 0, &[0; 3]);
    core::array::from_fn(|i| b[i])
}

fn chacha_words(b: &[u8; 64]) -> [u32; 8] {
    core::array::from_fn(|i| u32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]))
}

/// 32 bytes from the best source, plus TSC and clock mixed in.
fn entropy() -> ([u8; 32], Source) {
    let mut e = [0u8; 32];
    let hw = if has_rdseed() {
        (0..4).map(|_| rdseed()).collect::<Option<alloc::vec::Vec<u64>>>().map(|v| (v, Source::Rdseed))
    } else {
        None
    };
    let hw = hw.or_else(|| if has_rdrand() { (0..4).map(|_| rdrand()).collect::<Option<alloc::vec::Vec<u64>>>().map(|v| (v, Source::Rdrand)) } else { None });
    let source = match hw {
        Some((words, s)) => {
            for (i, w) in words.iter().enumerate() {
                e[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
            }
            s
        }
        None => {
            e = jitter_entropy();
            Source::Jitter
        }
    };
    let extra = time::rdtsc() ^ time::now_ns().rotate_left(32);
    for (i, b) in extra.to_le_bytes().iter().enumerate() {
        e[i] ^= b;
    }
    (e, source)
}

/// Fills `buf` with random bytes (getrandom, TCP sequence numbers, ports).
/// Any context: the lock is held with interrupts off (an interrupt on the
/// same CPU can't find it taken), 4 KiB at a time so that stays short.
pub fn fill(buf: &mut [u8]) {
    for part in buf.chunks_mut(4096) {
        crate::memory::critical(|| fill_part(part));
    }
}

fn fill_part(buf: &mut [u8]) {
    let mut g = STATE.lock();
    let now = time::now_ns();
    let st = g.get_or_insert_with(|| {
        let (seed, source) = entropy();
        kprintln!("random: ChaCha20 seeded from {}{}", source.name(), if source == Source::Jitter { " (no RDSEED/RDRAND: weak)" } else { "" });
        State { rng: Rng::new(&seed), source, since_bytes: 0, seeded_ns: now, reseeds: 0 }
    });
    if st.since_bytes >= RESEED_BYTES || now.saturating_sub(st.seeded_ns) >= RESEED_NS {
        let (e, source) = entropy();
        st.rng.reseed(&e);
        st.source = source;
        st.since_bytes = 0;
        st.seeded_ns = now;
        st.reseeds += 1;
    }
    st.rng.fill(buf);
    st.since_bytes += buf.len() as u64;
}

pub fn u64() -> u64 {
    let mut b = [0u8; 8];
    fill(&mut b);
    u64::from_le_bytes(b)
}

/// (the source of the last seed, re-seeds so far); `None` before first use.
pub fn status() -> Option<(Source, u64)> {
    STATE.lock().as_ref().map(|s| (s.source, s.reseeds))
}
