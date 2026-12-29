//! The kernel log on the boot stick: `/logs/kernel.log`, next to VICE's
//! `vice.log` (ADR 0025), so a problem on a real PC can be looked at
//! without the debug image or a serial cable.
//!
//! Saved (whole, newest state; `write_atomic`) with the network state
//! (`net::report`) first:
//! - when VICE starts and when it ends or crashes (`vicerun`);
//! - 15, 30, 60 and 120 s after boot, then every 10 minutes;
//! - soon after network events (link up/down, DHCP lease), `request`;
//! - soon after a failure on a real drive's adapter, `request_drive`, also
//!   while VICE waits in a system call for the drive: `usb/iec.rs` calls
//!   `poll` in its pauses, where it holds no lock that saving needs (the
//!   owner's third XU1541 try left a log that ended before the problem).
//!
//! Writing to the stick takes a while, so it never happens in an interrupt:
//! `poll` runs at the start of VICE's system calls (process context, no
//! lock held), on the CPU that runs VICE.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::{fs, kprintln, time};

pub const PATH: &str = "/logs/kernel.log";

static ENABLED: AtomicBool = AtomicBool::new(false);
static SAVING: AtomicBool = AtomicBool::new(false);
static EVENT: AtomicBool = AtomicBool::new(false);
/// The event is the drive's (for the log line only).
static DRIVE: AtomicBool = AtomicBool::new(false);
/// Next scheduled save (ms since boot).
static NEXT_MS: AtomicU64 = AtomicU64::new(15_000);
/// Earliest save after an event (ms since boot): events come in bursts.
static EVENT_AT: AtomicU64 = AtomicU64::new(0);

const SCHEDULE_MS: [u64; 4] = [15_000, 30_000, 60_000, 120_000];
const LATER_MS: u64 = 600_000;
const EVENT_DELAY_MS: u64 = 2_000;

fn now_ms() -> u64 {
    time::fast_now_ns() / 1_000_000
}

/// Save from now on (the boot path that runs VICE; not in tests).
pub fn enable() {
    ENABLED.store(true, Ordering::SeqCst);
}

/// Something worth saving happened (any context, interrupts included).
pub fn request() {
    if !EVENT.swap(true, Ordering::SeqCst) {
        EVENT_AT.store(now_ms() + EVENT_DELAY_MS, Ordering::SeqCst);
    }
}

/// A failure on a real drive's adapter (any context).
pub fn request_drive() {
    DRIVE.store(true, Ordering::SeqCst);
    request();
}

/// Saves if a save is due. Cheap when none is (two atomic loads).
pub fn poll() {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let ms = now_ms();
    let event = EVENT.load(Ordering::Relaxed) && ms >= EVENT_AT.load(Ordering::Relaxed);
    if !event && ms < NEXT_MS.load(Ordering::Relaxed) {
        return;
    }
    if event {
        EVENT.store(false, Ordering::SeqCst);
    } else {
        let next = SCHEDULE_MS.iter().copied().find(|&t| t > ms).unwrap_or(ms + LATER_MS);
        NEXT_MS.store(next, Ordering::SeqCst);
    }
    let why = match (event, DRIVE.swap(false, Ordering::SeqCst) && event) {
        (true, true) => "drive event",
        (true, false) => "network event",
        _ => "scheduled",
    };
    save(why);
}

/// Writes the log now (with the network state).
pub fn save(why: &str) {
    if !ENABLED.load(Ordering::Relaxed) || SAVING.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::net::report();
    kprintln!("klog: saving to {PATH} at {} ms ({why})", now_ms());
    let text = crate::serial::history();
    if let Err(e) = fs::write_atomic(PATH, &text) {
        kprintln!("klog: could not write {PATH}: {e:?}");
    }
    SAVING.store(false, Ordering::SeqCst);
}
