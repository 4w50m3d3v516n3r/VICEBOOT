//! Receive acceptance test for real network cards (ADR 0025 addenda 7, 8),
//! driven by `tools/rx_blaster.py` on another PC in the same network.
//!
//! The blaster sends UDP broadcasts to port [`PORT`]. Payload: `VBRX`,
//! sequence (u32 BE), frames in the phase (u32 BE), phase (u8: 1 steady,
//! 2 burst, 3 end, 4 stream = `--loop`), reserved (u8), payload size (u16
//! BE), then pattern bytes `(seq * 31 + i) & 0xFF` for every offset `i` from
//! 16 on. The frames are taken here before the IP stack sees them, so the
//! test needs no address (it runs before DHCP works).
//!
//! Per phase: frames whole (`ok`), damaged (`corrupt`: wrong size or
//! pattern), duplicates and missing sequence numbers. The r8169 driver counts
//! what never gets here: completions without data (untouched / zeroed /
//! partial), landing-zone hits, descriptor unavailable, FIFO overflow, and
//! completions of a blaster frame size whatever they hold.
//!
//! While blaster frames arrive (seen here or by their size in the driver), a
//! status line is logged and the kernel log saved every 5 s, and the variant
//! matrix lines are repeated every 60 s; nothing waits for an intact frame.
//! The phase 1/2 result is logged at the end marker or 3 s after the last
//! test frame.
//!
//! Pass (phases 1/2): every steady frame ok, no landing-zone hit, nothing
//! corrupt or empty, burst losses only together with descriptor-unavailable /
//! FIFO overflow.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use core::sync::atomic::{AtomicU64, Ordering};

use spin::Mutex;

use crate::kprintln;

pub const PORT: u16 = 47099;
const MAGIC: &[u8; 4] = b"VBRX";
const HEADER: usize = 16;
const MAX_TOTAL: u32 = 200_000;
const QUIET_MS: u64 = 3_000;
const STATUS_MS: u64 = 5_000;
const MATRIX_REPEAT_MS: u64 = 60_000;

#[derive(Default)]
struct Phase {
    total: u32,
    seen: Vec<u64>,
    ok: u32,
    corrupt: u32,
    dup: u32,
}

impl Phase {
    fn missing(&self) -> u32 {
        let got: u32 = self.seen.iter().map(|w| w.count_ones()).sum();
        self.total.saturating_sub(got)
    }
}

/// `--loop`: an open-ended stream, counted without a bitmap.
#[derive(Default, Clone, Copy)]
struct Stream {
    received: u64,
    ok: u64,
    corrupt: u64,
    first_seq: Option<u32>,
    max_seq: u32,
}

impl Stream {
    fn missing(&self) -> u64 {
        self.first_seq.map_or(0, |f| (self.max_seq.wrapping_sub(f) as u64 + 1).saturating_sub(self.received))
    }
}

/// Driver counters (all r8169 devices together).
#[derive(Clone, Copy, Default)]
struct Snap {
    intact: u64,
    empty: u64,
    zone_hits: u64,
    blaster: u64,
    rdu: u64,
    fifo: u64,
}

fn snap() -> Snap {
    let mut s = Snap::default();
    for d in super::r8169::devices() {
        let c = d.counters();
        s.intact += c.intact;
        s.empty += c.untouched + c.zeroed + c.partial;
        s.zone_hits += c.zone_hits;
        s.blaster += c.blaster;
        s.rdu += c.rdu;
        s.fifo += c.fifo_over;
    }
    s
}

struct Run {
    phases: [Phase; 2],
    /// Test-port frames too short or without the magic.
    malformed: u32,
    start: Snap,
    last_ms: u64,
    /// The end marker arrived.
    ended: bool,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
static STREAM: Mutex<Stream> = Mutex::new(Stream { received: 0, ok: 0, corrupt: 0, first_seq: None, max_seq: 0 });
static LAST_STATUS_MS: AtomicU64 = AtomicU64::new(0);
static LAST_MATRIX_MS: AtomicU64 = AtomicU64::new(0);
static LAST_BLASTER: AtomicU64 = AtomicU64::new(0);
static LAST_FRAME_MS: AtomicU64 = AtomicU64::new(0);

fn pattern_ok(payload: &[u8], seq: u32) -> bool {
    payload[HEADER..].iter().enumerate().all(|(k, &b)| b == (seq.wrapping_mul(31) as usize + HEADER + k) as u8)
}

/// Looks at one received Ethernet frame; true if it was a test frame (then
/// it is counted and not handed to the IP stack).
pub fn frame(f: &[u8], now_ms: u64) -> bool {
    if f.len() < 14 + 20 + 8 || f[12..14] != [0x08, 0x00] {
        return false;
    }
    let ip = &f[14..];
    let ihl = (ip[0] & 0x0F) as usize * 4;
    if ip[0] >> 4 != 4 || ip[9] != 17 || ihl < 20 || ip.len() < ihl + 8 {
        return false;
    }
    let udp = &ip[ihl..];
    if u16::from_be_bytes([udp[2], udp[3]]) != PORT {
        return false;
    }
    let udp_len = u16::from_be_bytes([udp[4], udp[5]]) as usize;
    let payload = &udp[8..udp.len().min(udp_len.max(8))];
    LAST_FRAME_MS.store(now_ms.max(1), Ordering::Relaxed);
    let valid = payload.len() >= HEADER && &payload[..4] == MAGIC;
    // Stream frames (`--loop`) are counted on their own: no run, no bitmap.
    if valid && payload[12] == 4 {
        let seq = u32::from_be_bytes(payload[4..8].try_into().unwrap());
        let size = u16::from_be_bytes([payload[14], payload[15]]) as usize;
        let whole = size == payload.len() && udp_len == size + 8 && pattern_ok(payload, seq);
        let mut s = STREAM.lock();
        s.received += 1;
        if whole {
            s.ok += 1;
        } else {
            s.corrupt += 1;
        }
        if s.first_seq.is_none() {
            s.first_seq = Some(seq);
            kprintln!("rxtest: stream frames arriving at {now_ms} ms (first sequence {seq})");
        }
        s.max_seq = s.max_seq.max(seq);
        return true;
    }
    let mut g = RUN.lock();
    // The end marker comes three times: once the test is reported, the
    // repeats must not start a new, empty run.
    if g.is_none() && valid && payload[12] == 3 {
        return true;
    }
    let run = g.get_or_insert_with(|| {
        kprintln!("rxtest: test frames arriving at {now_ms} ms");
        Run { phases: [Phase::default(), Phase::default()], malformed: 0, start: snap(), last_ms: now_ms, ended: false }
    });
    run.last_ms = now_ms;
    if !valid {
        run.malformed += 1;
        return true;
    }
    let seq = u32::from_be_bytes(payload[4..8].try_into().unwrap());
    let total = u32::from_be_bytes(payload[8..12].try_into().unwrap());
    let phase = payload[12];
    let size = u16::from_be_bytes([payload[14], payload[15]]) as usize;
    if phase == 3 {
        // Reported from `poll`, outside the stack's lock (`net::report`
        // takes it, and this runs inside the stack's receive).
        run.ended = true;
        return true;
    }
    if !(1..=2).contains(&phase) || total == 0 || total > MAX_TOTAL || seq >= total {
        run.malformed += 1;
        return true;
    }
    let p = &mut run.phases[phase as usize - 1];
    if p.total != total {
        *p = Phase { total, seen: vec![0; (total as usize).div_ceil(64)], ..Phase::default() };
    }
    let whole = size == payload.len() && udp_len == size + 8 && pattern_ok(payload, seq);
    let (w, bit) = (seq as usize / 64, 1u64 << (seq % 64));
    if p.seen[w] & bit != 0 {
        p.dup += 1;
    }
    p.seen[w] |= bit;
    if whole {
        p.ok += 1;
    } else {
        p.corrupt += 1;
    }
    true
}

/// Every tick, outside the stack lock: report a finished test (end marker,
/// or quiet for QUIET_MS); while blaster frames arrive, a status line and a
/// log save every 5 s.
pub fn poll(now_ms: u64) {
    if let Some(mut g) = RUN.try_lock()
        && let Some(why) = g.as_ref().and_then(|r| {
            if r.ended {
                Some("end marker")
            } else if now_ms.saturating_sub(r.last_ms) >= QUIET_MS {
                Some("3 s without test frames")
            } else {
                None
            }
        })
    {
        let r = g.take();
        drop(g);
        if let Some(r) = r {
            report(r, why);
        }
    }
    if now_ms.saturating_sub(LAST_STATUS_MS.load(Ordering::Relaxed)) < STATUS_MS {
        return;
    }
    LAST_STATUS_MS.store(now_ms, Ordering::Relaxed);
    let now = snap();
    let blaster_moved = now.blaster != LAST_BLASTER.swap(now.blaster, Ordering::Relaxed);
    let last_frame = LAST_FRAME_MS.load(Ordering::Relaxed);
    let frames_recent = last_frame != 0 && now_ms.saturating_sub(last_frame) < STATUS_MS;
    if !blaster_moved && !frames_recent {
        return;
    }
    let s = STREAM.try_lock().map(|s| *s).unwrap_or_default();
    kprintln!(
        "rxtest: status at {now_ms} ms: stream received {} (ok {}, corrupt {}, missing ~{}, sequence up to {}); r8169: intact {}, without data {}, blaster-size 346/1046/1518 completions {} (3 of every 4 stream frames), landing-zone hits {}, descriptor unavailable {}, FIFO overflow {}",
        s.received,
        s.ok,
        s.corrupt,
        s.missing(),
        s.max_seq,
        now.intact,
        now.empty,
        now.blaster,
        now.zone_hits,
        now.rdu,
        now.fifo
    );
    if now_ms.saturating_sub(LAST_MATRIX_MS.load(Ordering::Relaxed)) >= MATRIX_REPEAT_MS {
        LAST_MATRIX_MS.store(now_ms, Ordering::Relaxed);
        let lines = super::r8169::matrix_lines();
        if !lines.is_empty() {
            kprintln!("rxtest: the variant matrix so far:");
            for l in lines {
                kprintln!("{l}");
            }
        }
    }
    crate::logsave::request();
}

fn report(r: Run, why: &str) {
    let now = snap();
    let empty = now.empty - r.start.empty;
    let rdu = now.rdu - r.start.rdu;
    let fifo = now.fifo - r.start.fifo;
    let zone = now.zone_hits - r.start.zone_hits;
    let line = |name: &str, p: &Phase| -> String {
        format!("{name}: {} sent, ok {}, corrupt {}, duplicate {}, missing {}", p.total, p.ok, p.corrupt, p.dup, p.missing())
    };
    let [steady, burst] = &r.phases;
    kprintln!("rxtest: result ({why})");
    kprintln!("rxtest: {}", line("steady", steady));
    kprintln!("rxtest: {}", line("burst", burst));
    kprintln!(
        "rxtest: during the test: without data {empty}, descriptor unavailable {rdu}, FIFO overflow {fifo}, malformed {}, landing-zone hits {zone}",
        r.malformed
    );
    let mut fails = Vec::new();
    if steady.total == 0 || steady.ok != steady.total {
        fails.push(format!("steady {}/{} ok", steady.ok, steady.total));
    }
    if zone != 0 {
        fails.push("landing-zone hits".into());
    }
    if steady.corrupt + burst.corrupt + r.malformed != 0 || empty != 0 {
        fails.push("corrupt, malformed or empty frames".into());
    }
    if burst.total == 0 {
        fails.push("no burst seen".into());
    } else if burst.missing() > 0 && rdu + fifo == 0 {
        fails.push(format!("{} burst frames missing without descriptor-unavailable/FIFO overflow", burst.missing()));
    }
    if fails.is_empty() {
        kprintln!("rxtest: PASS");
    } else {
        kprintln!("rxtest: FAIL: {}", fails.join("; "));
    }
    super::report();
    crate::logsave::request();
}
