//! Device files for VICE (Phase 9, ADR 0018): `/dev/vbvideo`, `/dev/vbaudio`,
//! `/dev/vbinput`, plus `/dev/null` and `/dev/zero`. The C side of the
//! interface is `vice-port/include/viceboot.h`; keep both in sync.
//!
//! Input is translated here, in Rust, with the tested `c64keymap` (positional
//! layout, ADR 0011): VICE receives C64 matrix presses, RESTORE and joystick
//! bits, not PC key codes.

use alloc::collections::VecDeque;

use spin::Mutex;

use super::sys::{EINVAL, ENOTTY, R, get, put, ubuf};
use crate::gfx::{self, Frame, Options, Rect, Standard};
use crate::input::{self, Event};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dev {
    Video,
    Audio,
    Input,
    Null,
    Zero,
}

pub const VB_IOC_PRESENT: u64 = 0x5642_0001;
pub const VB_IOC_SCREEN_INFO: u64 = 0x5642_0002;
pub const VB_IOC_AUDIO_SPACE: u64 = 0x5642_0010;
pub const VB_IOC_AUDIO_RATE: u64 = 0x5642_0011;
pub const VB_IOC_AUDIO_LATENCY: u64 = 0x5642_0012;

const VB_EV_KEY: u8 = 1;
const VB_EV_RESTORE: u8 = 2;
const VB_EV_JOY: u8 = 3;
const VB_EV_HOSTKEY: u8 = 4;
const VB_KEY_DOWN: u8 = 0x01;
const VB_KEY_SHIFT_ON: u8 = 0x10;
const VB_KEY_SHIFT_OFF: u8 = 0x20;

pub fn open(path: &str) -> Option<Dev> {
    Some(match path {
        "/dev/vbvideo" => Dev::Video,
        "/dev/vbaudio" => Dev::Audio,
        "/dev/vbinput" => Dev::Input,
        "/dev/null" => Dev::Null,
        "/dev/zero" => Dev::Zero,
        _ => return None,
    })
}

/// `struct vb_event` (8 bytes).
#[derive(Clone, Copy)]
struct VbEvent {
    ty: u8,
    a: u8,
    b: u8,
    c: u8,
    value: u32,
}

struct Translator {
    pending: VecDeque<VbEvent>,
    shift_lock: bool,
    joy: [u8; 2],
}

static XLATE: Mutex<Translator> = Mutex::new(Translator { pending: VecDeque::new(), shift_lock: false, joy: [0; 2] });

/// Gamepad state → C64 joystick bits (stick or D-pad, any of the first four
/// buttons is fire).
pub fn pad_bits(s: &input::PadState) -> u8 {
    let mut b = 0;
    let (x, y) = (s.axes[0], s.axes[1]);
    if y < -16384 {
        b |= 0x01;
    }
    if y > 16384 {
        b |= 0x02;
    }
    if x < -16384 {
        b |= 0x04;
    }
    if x > 16384 {
        b |= 0x08;
    }
    b |= match s.hat {
        0 => 0x01,
        1 => 0x01 | 0x08,
        2 => 0x08,
        3 => 0x02 | 0x08,
        4 => 0x02,
        5 => 0x02 | 0x04,
        6 => 0x04,
        7 => 0x01 | 0x04,
        _ => 0,
    };
    if s.buttons & 0xF != 0 {
        b |= 0x10;
    }
    b
}

impl Translator {
    fn translate(&mut self, e: Event) {
        match e {
            Event::Key { usage, down, .. } => match c64keymap::positional(usage) {
                Some(m) => match m.target {
                    c64keymap::Target::Matrix(k) => {
                        let mut c = if down { VB_KEY_DOWN } else { 0 };
                        c |= match m.shift {
                            c64keymap::Shift::On => VB_KEY_SHIFT_ON,
                            c64keymap::Shift::Off => VB_KEY_SHIFT_OFF,
                            c64keymap::Shift::AsIs => 0,
                        };
                        self.pending.push_back(VbEvent { ty: VB_EV_KEY, a: k.row, b: k.col, c, value: 0 });
                    }
                    c64keymap::Target::Restore => self.pending.push_back(VbEvent { ty: VB_EV_RESTORE, a: 0, b: 0, c: down as u8, value: 0 }),
                    c64keymap::Target::ShiftLock => {
                        if down {
                            // A latching left SHIFT (row 1, column 7).
                            self.shift_lock = !self.shift_lock;
                            self.pending.push_back(VbEvent { ty: VB_EV_KEY, a: 1, b: 7, c: self.shift_lock as u8, value: 0 });
                        }
                    }
                },
                None => self.pending.push_back(VbEvent { ty: VB_EV_HOSTKEY, a: usage, b: 0, c: down as u8, value: 0 }),
            },
            Event::Gamepad { pad, state, .. } => {
                // First pad: control port 2 (where most games read), second: port 1.
                let port = if pad == 0 { 2 } else if pad == 1 { 1 } else { return };
                let bits = pad_bits(&state);
                if self.joy[port as usize - 1] != bits {
                    self.joy[port as usize - 1] = bits;
                    self.pending.push_back(VbEvent { ty: VB_EV_JOY, a: port, b: 0, c: 0, value: bits as u32 });
                }
            }
            _ => {}
        }
    }
}

fn read_input(buf: &mut [u8]) -> R {
    let mut x = XLATE.lock();
    let mut n = 0;
    while n + 8 <= buf.len() {
        if x.pending.is_empty() {
            match input::pop() {
                Some(e) => {
                    x.translate(e);
                    continue;
                }
                None => break,
            }
        }
        let e = x.pending.pop_front().unwrap();
        buf[n..n + 8].copy_from_slice(&[e.ty, e.a, e.b, e.c, e.value as u8, (e.value >> 8) as u8, (e.value >> 16) as u8, (e.value >> 24) as u8]);
        n += 8;
    }
    Ok(n as i64)
}

/// Without audio hardware, `/dev/vbaudio` is a sink that plays nothing but
/// drains at the sample rate, with the same queue limit as the real output.
/// VICE uses the sound device as its clock, so it keeps real time either way
/// (and sees no difference when a sound device appears later).
struct NullSink {
    /// Frames "queued" at `at_ns`.
    level: u64,
    at_ns: u64,
}

const NULL_RATE: u64 = 48000;
static NULL_SINK: Mutex<NullSink> = Mutex::new(NullSink { level: 0, at_ns: 0 });
/// Queue limit in frames for the sink (VB_IOC_AUDIO_LATENCY), default 40 ms.
static NULL_MAX: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(NULL_RATE * 40 / 1000);

impl NullSink {
    fn level_now(&mut self) -> u64 {
        let now = crate::time::now_ns();
        let played = (now.saturating_sub(self.at_ns)) * NULL_RATE / 1_000_000_000;
        if played > 0 {
            if played > self.level && self.level > 0 {
                // Ran empty: the writer was late, the time is lost (like a real device).
                NULL_UNDERRUNS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
            self.level = self.level.saturating_sub(played);
            // Advance only by the time the played frames took (no drift from rounding).
            self.at_ns = if self.level == 0 { now } else { self.at_ns + played * 1_000_000_000 / NULL_RATE };
        }
        self.level
    }
}

/// Times the null sink ran empty while something had been queued (tests).
pub static NULL_UNDERRUNS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

fn null_space() -> u64 {
    let max = NULL_MAX.load(core::sync::atomic::Ordering::Relaxed);
    max.saturating_sub(NULL_SINK.lock().level_now())
}

fn write_null(frames: usize) {
    let max = NULL_MAX.load(core::sync::atomic::Ordering::Relaxed);
    let mut done = 0u64;
    while done < frames as u64 {
        let n = {
            let mut s = NULL_SINK.lock();
            let level = s.level_now();
            let n = (frames as u64 - done).min(max.saturating_sub(level));
            s.level += n;
            n
        };
        if n == 0 {
            crate::cpu::idle();
        }
        done += n;
    }
}

/// Queues the whole buffer of 16-bit stereo frames, waiting while the queue is full.
fn write_audio(buf: &[u8]) -> R {
    if !crate::audio::active() {
        write_null(buf.len() / 4);
        return Ok(buf.len() as i64);
    }
    let frames = buf.len() / 4;
    let mut samples = alloc::vec![0i16; frames * 2];
    for (i, s) in samples.iter_mut().enumerate() {
        *s = i16::from_le_bytes([buf[i * 2], buf[i * 2 + 1]]);
    }
    let mut done = 0;
    while done < frames {
        let n = crate::audio::write(&samples[done * 2..]);
        if n == 0 {
            crate::cpu::idle();
        }
        done += n;
    }
    Ok((frames * 4) as i64)
}

pub fn read(d: Dev, buf: &mut [u8]) -> R {
    match d {
        Dev::Input => read_input(buf),
        Dev::Zero => {
            buf.fill(0);
            Ok(buf.len() as i64)
        }
        _ => Ok(0),
    }
}

pub fn write(d: Dev, buf: &[u8]) -> R {
    match d {
        Dev::Audio => write_audio(buf),
        Dev::Null | Dev::Zero => Ok(buf.len() as i64),
        _ => Err(EINVAL),
    }
}

/// `struct vb_present`.
#[repr(C)]
#[derive(Clone, Copy)]
struct VbPresent {
    pixels: u64,
    width: u32,
    height: u32,
    pitch: u32,
    flags: u32,
}

/// Frames presented, and when the first and the latest one were (ns since boot).
pub static FRAMES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static FIRST_FRAME_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static LAST_FRAME_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// When frame 50 was presented (rates measured from there skip the start-up).
pub static FRAME50_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// The longest time between two frames, and the frame that ended it.
pub static MAX_GAP_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub static MAX_GAP_FRAME: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Forget the frame statistics (tests).
pub fn reset_frame_stats() {
    use core::sync::atomic::Ordering::Relaxed;
    FRAMES.store(0, Relaxed);
    FIRST_FRAME_NS.store(0, Relaxed);
    LAST_FRAME_NS.store(0, Relaxed);
    FRAME50_NS.store(0, Relaxed);
    MAX_GAP_NS.store(0, Relaxed);
    MAX_GAP_FRAME.store(0, Relaxed);
}

fn present(arg: u64) -> R {
    let p: VbPresent = get(arg)?;
    if p.width == 0 || p.height == 0 || p.width > 4096 || p.height > 4096 || p.pitch < p.width * 4 || p.pitch % 4 != 0 {
        return Err(EINVAL);
    }
    let bytes = ubuf(p.pixels, p.pitch as u64 * p.height as u64)?;
    let stride = (p.pitch / 4) as usize;
    let owned: alloc::vec::Vec<u32>;
    let px: &[u32] = if (bytes.as_ptr() as usize).is_multiple_of(4) {
        // SAFETY: aligned, inside the checked user buffer, u32 has no invalid values.
        unsafe { core::slice::from_raw_parts(bytes.as_ptr() as *const u32, bytes.len() / 4) }
    } else {
        owned = bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        &owned
    };
    let f = Frame {
        pixels: px,
        width: stride as u32,
        height: p.height,
        standard: if p.flags & 4 != 0 { Standard::Ntsc } else { Standard::Pal },
        show: Rect { x: 0, y: 0, w: p.width, h: p.height },
    };
    gfx::present(&f, Options { aspect: p.flags & 1 != 0, scanlines: p.flags & 2 != 0 }).map_err(|_| EINVAL)?;
    use core::sync::atomic::Ordering::Relaxed;
    let now = crate::time::now_ns();
    let n = FRAMES.fetch_add(1, Relaxed);
    if n == 0 {
        FIRST_FRAME_NS.store(now, Relaxed);
    } else {
        let gap = now - LAST_FRAME_NS.load(Relaxed);
        if gap > MAX_GAP_NS.load(Relaxed) {
            MAX_GAP_NS.store(gap, Relaxed);
            MAX_GAP_FRAME.store(n, Relaxed);
        }
    }
    if n == 50 {
        FRAME50_NS.store(now, Relaxed);
    }
    LAST_FRAME_NS.store(now, Relaxed);
    Ok(0)
}

pub const VB_IOC_READY: u64 = 0x5642_0003;

/// When VICE first showed BASIC's READY prompt (ns since the kernel started; 0 = not yet).
pub static READY_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Normal boot (`main`): tell the test harness, once, that the READY screen is
/// up (screen layout, PASS, HOLD) one second after READY.
pub static ANNOUNCE_READY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static READY_FRAME: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

fn ready(frame: u64) -> R {
    use core::sync::atomic::Ordering::Relaxed;
    let now = crate::time::now_ns();
    if READY_NS.compare_exchange(0, now, Relaxed, Relaxed).is_ok() {
        READY_FRAME.store(FRAMES.load(Relaxed), Relaxed);
        // Boot-time report (SPEC Phase 9): from the kernel's start, and from CPU
        // reset where the TSC counts from there and can be trusted.
        let since_reset = if crate::time::tsc_trusted() && crate::time::tsc_hz() > 0 {
            alloc::format!(", {} ms after CPU reset (TSC)", crate::time::rdtsc() / (crate::time::tsc_hz() / 1000))
        } else {
            alloc::string::String::new()
        };
        crate::kprintln!(
            "vice.ready: READY on screen {} ms after the kernel started{since_reset} (VICE started at {} ms, first frame at {} ms, VICE frame {frame})",
            now / 1_000_000,
            super::STARTED_NS.load(Relaxed) / 1_000_000,
            FIRST_FRAME_NS.load(Relaxed) / 1_000_000
        );
    }
    Ok(0)
}

/// After every presented frame: the boot harness announcement, one second
/// (50 frames) after READY, with the layout the screenshot check needs.
fn after_present() {
    use core::sync::atomic::Ordering::Relaxed;
    if !ANNOUNCE_READY.load(Relaxed) || READY_NS.load(Relaxed) == 0 {
        return;
    }
    if FRAMES.load(Relaxed) < READY_FRAME.load(Relaxed) + 50 {
        return;
    }
    if ANNOUNCE_READY.swap(false, Relaxed) {
        if let (Some(l), Some(fb)) = (gfx::layout(), crate::fb::FB.get()) {
            crate::kprintln!(
                "vice: screen {}x{} frame {}x{} out {},{} {}x{} scale {}",
                fb.width,
                fb.height,
                l.src.w,
                l.src.h,
                l.out.x,
                l.out.y,
                l.out.w,
                l.out.h,
                l.sy
            );
        }
        crate::exit::announce_pass_hold();
    }
}

pub fn ioctl(d: Dev, req: u64, arg: u64) -> R {
    match (d, req) {
        (Dev::Video, VB_IOC_PRESENT) => {
            let r = present(arg);
            after_present();
            r
        }
        (Dev::Video, VB_IOC_READY) => ready(arg),
        (Dev::Video, VB_IOC_SCREEN_INFO) => {
            let (w, h) = crate::fb::FB.get().map_or((0, 0), |f| (f.width, f.height));
            put(arg, [w, h])?;
            Ok(0)
        }
        (Dev::Audio, VB_IOC_AUDIO_SPACE) => Ok(match crate::audio::stats() {
            Some(s) => s.max_latency_frames.saturating_sub(crate::audio::queued_frames()) as i64,
            None => null_space() as i64,
        }),
        (Dev::Audio, VB_IOC_AUDIO_RATE) => Ok(crate::audio::stats().map_or(NULL_RATE as i64, |s| s.rate as i64)),
        (Dev::Audio, VB_IOC_AUDIO_LATENCY) => {
            let rate = crate::audio::stats().map_or(NULL_RATE, |s| s.rate as u64);
            let ms = (arg * 1000 / rate).clamp(10, 200);
            crate::audio::set_max_latency_ms(ms as u32);
            NULL_MAX.store(NULL_RATE * ms / 1000, core::sync::atomic::Ordering::Relaxed);
            Ok(0)
        }
        _ => Err(ENOTTY),
    }
}

/// (readable, writable) for poll/select.
pub fn readiness(d: Dev) -> (bool, bool) {
    match d {
        Dev::Input => (!XLATE.lock().pending.is_empty() || input::pending(), false),
        Dev::Audio => (false, true),
        _ => (true, true),
    }
}
