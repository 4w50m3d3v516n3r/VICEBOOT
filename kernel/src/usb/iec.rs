//! Real disk drives on a USB adapter (Phase 11.1, ADR 0031): a ZoomFloppy or
//! another board with the xum1541 firmware, or an XU1541.
//!
//! The protocols live in `shared/iecbridge`; this file gives them the xHCI
//! controller and keeps the one adapter that `/dev/iec0` talks to
//! (`user/dev.rs`). Everything is at the level of the C64's KERNAL: no fast
//! loaders, nothing cycle-exact.
//!
//! Every call blocks until the adapter answers. For one byte that is a few
//! milliseconds; a drive that is busy stops the caller for as long as it takes
//! (the limits are in `iecbridge`).

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};

use iecbridge::direct::Direct;
use iecbridge::xu1541::Xu1541;
use iecbridge::xum1541::Xum1541;
use iecbridge::{Bridge, Error, Info, Kind, Usb, UsbError as E};
use spin::Mutex;

use super::desc::EndpointDesc;
use super::xhci::{CC_STALL, Controller, UsbDevice, UsbError};
use crate::dma::DmaBuf;
use crate::{kprintln, time};

/// Most bytes in one read or write through `/dev/iec0`.
pub const MAX_IO: usize = 4096;

/// Class request to the device, OUT and IN.
const CLASS_OUT: u8 = 0x20;
const CLASS_IN: u8 = 0xA0;

fn dci(ep: &EndpointDesc) -> u8 {
    ep.number() * 2 + ep.is_in() as u8
}

/// An adapter's USB side on an xHCI controller.
struct Xhci {
    c: &'static Controller,
    slot: u8,
    root_port: u8,
    /// Bulk IN and OUT; the XU1541 has none.
    bulk: Option<(EndpointDesc, EndpointDesc)>,
    buf: DmaBuf,
}

/// Failed control transfers logged so far: the first ones tell what went wrong with a real
/// adapter; later ones would only fill the log.
static LOGGED: AtomicU32 = AtomicU32::new(0);
const LOG_AT_MOST: u32 = 40;

/// Logs a failed control transfer: which request, how it failed, and when. Not the XU1541's
/// question for a result: that one fails whenever the adapter is still at work, which is how
/// its protocol goes (`iecbridge::xu1541`); the bridge counts those ([`Bridge::report`]).
fn log_failure(request: u8, value: u16, len: usize, e: UsbError, started_ns: u64, ms: u32) {
    if request == iecbridge::xu1541::GET_RESULT && ms <= iecbridge::xu1541::ASK_MS {
        return;
    }
    let n = LOGGED.fetch_add(1, Ordering::Relaxed);
    if n < LOG_AT_MOST {
        let took = (time::now_ns() - started_ns) / 1_000_000;
        kprintln!(
            "iec: control request {request} (value {value:#06x}, {len} B) failed after {took} ms of {ms}: {e:?}{}",
            if n + 1 == LOG_AT_MOST { "; no more of these are logged" } else { "" }
        );
        crate::logsave::request_drive();
    }
}

impl Xhci {
    /// What a failed transfer means. The kernel does not notice unplugging by
    /// itself (ADR 0021), so the port is asked.
    fn fail(&self, e: UsbError) -> E {
        if !self.c.root_port_connected(self.root_port) {
            return E::Gone;
        }
        match e {
            UsbError::Timeout => E::Timeout,
            UsbError::Completion(CC_STALL) => E::Stall,
            UsbError::NoDevice => E::Gone,
            _ => E::Other,
        }
    }

    /// One bulk transfer through `self.buf`. An error other than a stall or a
    /// timeout leaves the endpoint halted in the controller; clear that here.
    fn bulk(&mut self, ep: EndpointDesc, len: usize, ms: u32) -> Result<usize, E> {
        match self.c.bulk(self.slot, dci(&ep), self.buf.phys(), len, ms as u64) {
            Ok(n) => Ok(n),
            Err(e) => {
                let e = self.fail(e);
                if e == E::Other {
                    let _ = self.c.clear_halt(self.slot, dci(&ep), ep.address);
                }
                Err(e)
            }
        }
    }
}

impl Usb for Xhci {
    fn control_in(&mut self, request: u8, value: u16, index: u16, buf: &mut [u8], ms: u32) -> Result<usize, E> {
        let len = buf.len();
        let data = if buf.is_empty() { None } else { Some(buf) };
        let t0 = time::now_ns();
        self.c.control_timed(self.slot, CLASS_IN, request, value, index, data, false, ms as u64).map_err(|e| {
            log_failure(request, value, len, e, t0, ms);
            self.fail(e)
        })
    }

    fn control_out(&mut self, request: u8, value: u16, index: u16, data: &[u8], ms: u32) -> Result<(), E> {
        let mut copy = [0u8; iecbridge::xu1541::MAX_TRANSFER];
        let n = data.len().min(copy.len());
        copy[..n].copy_from_slice(&data[..n]);
        let data = if n == 0 { None } else { Some(&mut copy[..n]) };
        let t0 = time::now_ns();
        self.c.control_timed(self.slot, CLASS_OUT, request, value, index, data, true, ms as u64).map(|_| ()).map_err(|e| {
            log_failure(request, value, n, e, t0, ms);
            self.fail(e)
        })
    }

    fn bulk_out(&mut self, data: &[u8], ms: u32) -> Result<(), E> {
        let Some((_, out)) = self.bulk else { return Err(E::Other) };
        if data.len() > MAX_IO {
            return Err(E::Other);
        }
        // SAFETY: the buffer has MAX_IO bytes and no transfer is running on it.
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), self.buf.virt(), data.len()) };
        let n = self.bulk(out, data.len(), ms)?;
        if n == data.len() { Ok(()) } else { Err(E::Other) }
    }

    fn bulk_in(&mut self, buf: &mut [u8], ms: u32) -> Result<usize, E> {
        let Some((inp, _)) = self.bulk else { return Err(E::Other) };
        let want = buf.len().min(MAX_IO);
        let n = self.bulk(inp, want, ms)?.min(want);
        buf[..n].copy_from_slice(&self.buf.as_slice()[..n]);
        Ok(n)
    }

    fn clear_halt(&mut self) -> Result<(), E> {
        let Some((inp, out)) = self.bulk else { return Ok(()) };
        for ep in [inp, out] {
            self.c.clear_halt(self.slot, dci(&ep), ep.address).map_err(|e| self.fail(e))?;
        }
        Ok(())
    }

    fn now_ms(&self) -> u64 {
        time::now_ns() / 1_000_000
    }

    fn sleep_ms(&mut self, ms: u32) {
        // VICE may wait here in a system call for a long time; the log is saved meanwhile.
        // Safe: no transfer is pending, and nothing held here is needed for writing a file.
        // Only on VICE's CPU: `/real` reads its disks on another one (`fs/realfs.rs`), and the
        // log is saved by one CPU.
        if crate::percpu::current().index == 0 {
            crate::logsave::poll();
        }
        time::busy_wait_us(ms as u64 * 1000);
    }
}

/// One call to the adapter, for the log.
struct Call {
    at_ms: u64,
    what: &'static str,
    /// Device and secondary address, or the number of bytes.
    detail: (u16, u8),
    took_ms: u32,
    result: core::result::Result<usize, Error>,
}

/// How many calls are kept.
const TRACE: usize = 48;

/// The adapter with a record of the last calls: when something fails with a real drive, the
/// log shows what was asked of it, in order, and how long each call took.
struct Traced {
    inner: Box<dyn Bridge + Send>,
    calls: VecDeque<Call>,
}

impl Traced {
    fn note<T>(&mut self, what: &'static str, detail: (u16, u8), t0: u64, r: &core::result::Result<T, Error>, n: impl Fn(&T) -> usize) {
        if self.calls.len() == TRACE {
            self.calls.pop_front();
        }
        self.calls.push_back(Call { at_ms: t0 / 1_000_000, what, detail, took_ms: ((time::now_ns() - t0) / 1_000_000) as u32, result: r.as_ref().map(n).map_err(|e| *e) });
    }

    fn address(&mut self, what: &'static str, device: u8, secondary: u8, f: impl FnOnce(&mut dyn Bridge) -> core::result::Result<(), Error>) -> core::result::Result<(), Error> {
        let t0 = time::now_ns();
        let r = f(&mut *self.inner);
        self.note(what, (device as u16, secondary), t0, &r, |_| 0);
        r
    }
}

impl Bridge for Traced {
    fn info(&self) -> Info {
        self.inner.info()
    }
    fn listen(&mut self, device: u8, secondary: u8) -> core::result::Result<(), Error> {
        self.address("listen", device, secondary, |b| b.listen(device, secondary))
    }
    fn talk(&mut self, device: u8, secondary: u8) -> core::result::Result<(), Error> {
        self.address("talk", device, secondary, |b| b.talk(device, secondary))
    }
    fn open(&mut self, device: u8, secondary: u8) -> core::result::Result<(), Error> {
        self.address("open", device, secondary, |b| b.open(device, secondary))
    }
    fn close(&mut self, device: u8, secondary: u8) -> core::result::Result<(), Error> {
        self.address("close", device, secondary, |b| b.close(device, secondary))
    }
    fn unlisten(&mut self) -> core::result::Result<(), Error> {
        self.address("unlisten", 0, 0, |b| b.unlisten())
    }
    fn untalk(&mut self) -> core::result::Result<(), Error> {
        self.address("untalk", 0, 0, |b| b.untalk())
    }
    fn write(&mut self, data: &[u8]) -> core::result::Result<usize, Error> {
        let t0 = time::now_ns();
        let r = self.inner.write(data);
        self.note("write", (data.len() as u16, 0), t0, &r, |n| *n);
        r
    }
    fn read(&mut self, buf: &mut [u8]) -> core::result::Result<usize, Error> {
        let t0 = time::now_ns();
        let r = self.inner.read(buf);
        self.note("read", (buf.len() as u16, 0), t0, &r, |n| *n);
        r
    }
    fn read_stalling(&mut self, buf: &mut [u8], stall_ms: u32) -> core::result::Result<usize, Error> {
        let t0 = time::now_ns();
        let r = self.inner.read_stalling(buf, stall_ms);
        self.note("read", (buf.len() as u16, 0), t0, &r, |n| *n);
        r
    }
    fn eoi(&mut self) -> core::result::Result<bool, Error> {
        self.inner.eoi()
    }
    fn patience(&mut self, rounds: u32) {
        self.inner.patience(rounds)
    }
    fn reset(&mut self) -> core::result::Result<(), Error> {
        self.address("reset", 0, 0, |b| b.reset())
    }
    fn shutdown(&mut self) {
        self.inner.shutdown()
    }
    fn report(&self) -> String {
        self.inner.report()
    }
    fn fast(&self) -> bool {
        self.inner.fast()
    }
    // Single lines are asked for hundreds of times a second while a block is waited for:
    // they would push everything else out of the record.
    fn lines(&mut self) -> core::result::Result<u8, Error> {
        self.inner.lines()
    }
    fn set_lines(&mut self, set: u8, release: u8) -> core::result::Result<(), Error> {
        let t0 = time::now_ns();
        let r = self.inner.set_lines(set, release);
        self.note("lines", (set as u16, release), t0, &r, |_| 0);
        r
    }
    fn s2_write(&mut self, data: &[u8]) -> core::result::Result<(), Error> {
        let t0 = time::now_ns();
        let r = self.inner.s2_write(data);
        self.note("fast write", (data.len() as u16, 0), t0, &r, |_| data.len());
        r
    }
    fn s2_read(&mut self, buf: &mut [u8]) -> core::result::Result<(), Error> {
        let t0 = time::now_ns();
        let r = self.inner.s2_read(buf);
        self.note("fast read", (buf.len() as u16, 0), t0, &r, |_| buf.len());
        r
    }
    fn sleep_ms(&mut self, ms: u32) {
        self.inner.sleep_ms(ms)
    }
    fn now_ms(&self) -> u64 {
        self.inner.now_ms()
    }
}

/// The adapter behind `/dev/iec0`, and what the menu shows for it.
struct State {
    bridge: Traced,
    /// What the C64 has open on the drives, and the bytes on their way (`/dev/iec0`).
    direct: Direct,
}

/// How often a LISTEN from the C64 waits out the adapter's 20 s for a drive that holds the bus:
/// four minutes. Formatting a disk takes a minute and a half, validating a full one longer.
const C64_ROUNDS: u32 = 12;

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// The adapter's name, apart from it: the adapter is held for as long as a block takes, by
/// another CPU (`fs/realfs.rs`), and the menu must not wait for that.
static NAME: Mutex<Option<String>> = Mutex::new(None);
/// The adapter can do the fast transfer, which needs the whole bus ([`bus_taken`]).
static FAST: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Puts an adapter behind `/dev/iec0`, and the disks of its drives at `/real`
/// (`fs/realfs.rs`). Also the way in for the tests' simulated ones.
pub fn install(bridge: Box<dyn Bridge + Send>, name: &str) {
    crate::fs::realfs::forget();
    FAST.store(bridge.fast(), Ordering::Release);
    *STATE.lock() = Some(State { bridge: Traced { inner: bridge, calls: VecDeque::new() }, direct: Direct::new() });
    *NAME.lock() = Some(name.into());
    let _ = crate::fs::mount("/real", alloc::sync::Arc::new(crate::fs::realfs::RealFs));
}

/// Takes the adapter away again (tests).
pub fn remove() {
    let _ = crate::fs::unmount("/real");
    *NAME.lock() = None;
    crate::fs::realfs::forget();
    *STATE.lock() = None;
    FAST.store(false, Ordering::Release);
    CLAIMED.store(0, Ordering::Relaxed);
}

/// Drives (bit = number) whose disk `/real` has open.
static CLAIMED: AtomicU32 = AtomicU32::new(0);

/// Takes drive `device` for `/real`. False: it is taken already.
pub fn claim(device: u8) -> bool {
    let bit = 1u32 << (device & 31);
    CLAIMED.fetch_or(bit, Ordering::AcqRel) & bit == 0
}

/// The drives are used in another way from now on (`/real` takes one, the bus was reset): what
/// the C64 had open on them through `/dev/iec0` is no longer known.
pub fn forget_direct() {
    if let Some(s) = STATE.lock().as_mut() {
        s.direct.forget();
    }
}

pub fn release(device: u8) {
    CLAIMED.fetch_and(!(1u32 << (device & 31)), Ordering::AcqRel);
}

/// Is drive `device` taken by `/real`?
pub fn claimed(device: u8) -> bool {
    CLAIMED.load(Ordering::Acquire) & 1u32 << (device & 31) != 0
}

/// Is any drive taken by `/real`?
pub fn any_claimed() -> bool {
    CLAIMED.load(Ordering::Acquire) != 0
}

/// `/real` has a disk open on an adapter that reads it the fast way. That way's clock is the
/// ATN line, which every drive listens to: nothing else may be said on the bus meanwhile, to
/// no drive.
pub fn bus_taken() -> bool {
    any_claimed() && FAST.load(Ordering::Acquire)
}

/// Is there an adapter?
pub fn present() -> bool {
    NAME.lock().is_some()
}

/// The adapter's name for the user, if there is one.
pub fn name() -> Option<String> {
    NAME.lock().clone()
}

/// Runs `f` with the adapter. `None`: there is none. For everyone but the C64 ([`with_direct`]),
/// which is told that the bus was used in between: its drive talks or listens no more.
pub fn with<R>(f: impl FnOnce(&mut dyn Bridge) -> R) -> Option<R> {
    STATE.lock().as_mut().map(|s| {
        s.direct.interrupted();
        f(&mut s.bridge)
    })
}

/// Runs `f` with the adapter as the C64 uses it (`/dev/iec0`, `iecbridge::direct`): its calls
/// one by one, and a drive at a long job is waited for as a C64 waits. `None`: no adapter.
pub fn with_direct<R>(f: impl FnOnce(&mut Direct, &mut dyn Bridge) -> R) -> Option<R> {
    let mut state = STATE.lock();
    let s = state.as_mut()?;
    s.bridge.patience(C64_ROUNDS);
    let r = f(&mut s.direct, &mut s.bridge);
    s.bridge.patience(1);
    Some(r)
}

/// What went between the C64 and the drives through `/dev/iec0`, for the log and the tests.
pub fn direct_stats() -> Option<iecbridge::direct::Stats> {
    STATE.lock().as_ref().map(|s| s.direct.stats)
}

/// Writes the last calls to the adapter into the log, and what the adapter itself counted:
/// for a failure with a real drive. Not from inside [`with`].
pub fn log_trace(why: &str) {
    let (lines, report) = {
        let state = STATE.lock();
        let Some(s) = state.as_ref() else { return };
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        let first = s.bridge.calls.front().map_or(0, |c| c.at_ms);
        for c in &s.bridge.calls {
            let detail = match c.what {
                "write" | "read" | "fast write" | "fast read" => format!(" {}", c.detail.0),
                "unlisten" | "untalk" | "reset" => String::new(),
                _ => format!(" {}/{}", c.detail.0, c.detail.1),
            };
            let result = match &c.result {
                Ok(n) if matches!(c.what, "write" | "read") => format!("={n}"),
                Ok(_) if c.what.starts_with("fast") => String::new(),
                Ok(_) => String::new(),
                Err(e) => format!(" {e:?}!"),
            };
            let one = format!("+{} {}{detail}{result} {}ms", c.at_ms - first, c.what, c.took_ms);
            if line.len() + one.len() > 150 {
                lines.push(core::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push_str("; ");
            }
            line.push_str(&one);
        }
        if !line.is_empty() {
            lines.push(line);
        }
        let direct = s.direct.report();
        (lines, if direct.is_empty() { s.bridge.report() } else { format!("{}; for the C64: {direct}", s.bridge.report()) })
    };
    kprintln!("iec.trace: {why}: the last {} calls (start, call, result, time taken):", TRACE);
    for l in lines {
        kprintln!("iec.trace: {l}");
    }
    if !report.is_empty() {
        kprintln!("iec.stats: {report}");
    }
    crate::logsave::request_drive();
}

/// What the adapter counted so far, for the log.
pub fn report() -> String {
    STATE.lock().as_ref().map(|s| s.bridge.report()).unwrap_or_default()
}

fn why(e: Error) -> String {
    match e {
        Error::Firmware(major, minor) => format!("its firmware {major}.{minor:02x} is too old"),
        Error::Mode => "it is in another mode (a tape drive is connected, or its boot loader runs)".into(),
        Error::Unsupported => "it cannot do that".into(),
        Error::Timeout => "it does not answer".into(),
        e => format!("{e:?}"),
    }
}

fn attach(c: &'static Controller, d: &UsbDevice, kind: Kind) -> Result<(), String> {
    let text = d.product.as_deref().unwrap_or("");
    let buf = DmaBuf::new(MAX_IO, 4096, c.below_4g()).ok_or("no memory")?;
    let mut usb = Xhci { c, slot: d.slot, root_port: d.root_port, bulk: None, buf };
    match kind {
        Kind::Xum1541 => {
            let eps = d.config.interfaces.iter().filter(|i| i.alternate == 0).flat_map(|i| i.endpoints.iter());
            let inp = eps.clone().find(|e| e.kind == 2 && e.is_in()).copied().ok_or("no bulk IN endpoint")?;
            let out = eps.clone().find(|e| e.kind == 2 && !e.is_in()).copied().ok_or("no bulk OUT endpoint")?;
            c.configure_bulk(d.slot, &[&inp, &out]).map_err(|e| format!("configure endpoints: {e:?}"))?;
            usb.bulk = Some((inp, out));
            let x = Xum1541::open(usb).map_err(|(e, _)| why(e))?;
            let info = x.info();
            let name = format!("{text}, firmware {}", info.firmware.1);
            kprintln!("iec: {name}: {}", if info.drive_seen { "a drive answers" } else { "no drive answers yet (switched off?)" });
            install(Box::new(x), &name);
        }
        Kind::Xu1541 => {
            let x = Xu1541::open(usb).map_err(|(e, _)| why(e))?;
            let info = x.info();
            let name = format!("XU1541, firmware {}.{:02x}", info.firmware.0, info.firmware.1);
            // Its boot loader holds the USB code: an odd first number is AVR-USB, an even one
            // USBtiny (`xu1541/bootloader/readme.txt`).
            let usb_code = match x.loader {
                (0, 0) => "not told",
                (major, _) if major % 2 == 1 => "AVR-USB",
                _ => "USBtiny",
            };
            kprintln!(
                "iec: {name}, boot loader {}.{} (USB code: {usb_code}); what it says it can do: {:#06x}, the fast transfer for blocks {}",
                x.loader.0,
                x.loader.1,
                x.capabilities,
                if x.fast() { "included" } else { "not included" }
            );
            install(Box::new(x), &name);
        }
    }
    Ok(())
}

/// Finds the first adapter and opens it (called from `usb::init`).
pub fn attach_all() {
    for c in super::controllers() {
        let devices = c.devices.lock().clone();
        for d in devices {
            let Some(kind) = iecbridge::identify(d.desc.vendor, d.desc.product, d.product.as_deref().unwrap_or("")) else { continue };
            if present() {
                kprintln!("iec: a second adapter (slot {}) is not used", d.slot);
                continue;
            }
            if let Err(e) = attach(c, &d, kind) {
                kprintln!("iec: {:04x}:{:04x} \"{}\" is not used: {e}", d.desc.vendor, d.desc.product, d.product.as_deref().unwrap_or(""));
            }
        }
    }
}
