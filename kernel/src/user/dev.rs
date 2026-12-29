//! Device files for VICE (Phase 9, ADR 0018): `/dev/vbvideo`, `/dev/vbaudio`,
//! `/dev/vbinput`, plus `/dev/null` and `/dev/zero`, and `/dev/iec0` for real
//! disk drives on a USB adapter (Phase 11.1, ADR 0031). The C side of the
//! interface is `vice-port/include/viceboot.h`; keep both in sync.
//!
//! Input is translated here, in Rust, with the tested `c64keymap` (ADR 0011):
//! VICE receives C64 matrix presses, RESTORE and joystick bits, not PC key
//! codes. While VICE's settings menu is open (ADR 0019) the device is in UI
//! mode instead: keys arrive as host keys with the character they type, plus
//! mouse events.

use alloc::collections::VecDeque;

use spin::Mutex;

use super::sys::{EBUSY, EINVAL, EIO, ENODEV, ENOENT, ENOTTY, ENXIO, ETIMEDOUT, R, get, put, ubuf, ubuf_mut};
use crate::gfx::{self, Frame, Options, Rect, Standard};
use crate::input::{self, Event};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dev {
    Video,
    Audio,
    Input,
    Null,
    Zero,
    /// The serial bus of a real drive, `/dev/iec0`. It exists only while an
    /// adapter is there.
    Iec,
}

/// `/dev/iec0`: what the adapter is. Writes 4 bytes: kind (1 xum1541 and
/// ZoomFloppy, 2 XU1541), firmware major, minor, 1 if a drive answered.
pub const VB_IOC_IEC_INFO: u64 = 0x5642_0040;
/// Argument for the next four: device number | secondary address << 8.
pub const VB_IOC_IEC_LISTEN: u64 = 0x5642_0041;
pub const VB_IOC_IEC_TALK: u64 = 0x5642_0042;
pub const VB_IOC_IEC_OPEN: u64 = 0x5642_0043;
pub const VB_IOC_IEC_CLOSE: u64 = 0x5642_0044;
pub const VB_IOC_IEC_UNLISTEN: u64 = 0x5642_0045;
pub const VB_IOC_IEC_UNTALK: u64 = 0x5642_0046;
/// Argument: `struct vb_buf`. Returns the number of bytes the drive took.
pub const VB_IOC_IEC_WRITE: u64 = 0x5642_0047;
/// Argument: `struct vb_buf`. Returns the number of bytes read.
pub const VB_IOC_IEC_READ: u64 = 0x5642_0048;
/// Returns 1 if the last byte read came with EOI.
pub const VB_IOC_IEC_EOI: u64 = 0x5642_0049;
/// Resets every drive on the bus.
pub const VB_IOC_IEC_RESET: u64 = 0x5642_004A;

pub const VB_IOC_PRESENT: u64 = 0x5642_0001;
pub const VB_IOC_SCREEN_INFO: u64 = 0x5642_0002;
pub const VB_IOC_AUDIO_SPACE: u64 = 0x5642_0010;
pub const VB_IOC_AUDIO_RATE: u64 = 0x5642_0011;
pub const VB_IOC_AUDIO_LATENCY: u64 = 0x5642_0012;
/// Codec output volume 0..=100 % (settings menu, ADR 0023).
pub const VB_IOC_AUDIO_VOLUME: u64 = 0x5642_0013;
/// Codec mute: 0 / 1.
pub const VB_IOC_AUDIO_MUTE: u64 = 0x5642_0014;
/// Output choice: 0 = every output, else a key from VB_IOC_AUDIO_OUTPUT_INFO.
pub const VB_IOC_AUDIO_OUTPUT: u64 = 0x5642_0015;
/// arg = index: returns key | device << 16 (0 line out, 1 speaker, 2 headphones), ENOENT past the end.
pub const VB_IOC_AUDIO_OUTPUT_INFO: u64 = 0x5642_0016;
/// /dev/vbinput: 0 = C64 mode, 1 = UI mode (settings menu).
pub const VB_IOC_INPUT_MODE: u64 = 0x5642_0020;
/// /dev/vbinput: bit 0 = symbolic mapping (else positional), bits 8..15 = layout (0 US, 1 German).
pub const VB_IOC_KEYMAP: u64 = 0x5642_0021;
/// /dev/vbinput: bit 0 = swap gamepads (first pad on control port 1).
pub const VB_IOC_JOYMAP: u64 = 0x5642_0022;
/// /dev/vbinput: 1 = report the mouse in C64 mode too (VICE's `Mouse` resource: 1351, paddles, ...).
pub const VB_IOC_MOUSE: u64 = 0x5642_0023;
/// /dev/vbvideo: arg = &struct { u64 buf; u64 len }: copies the newest kernel log text, returns its length.
pub const VB_IOC_KLOG: u64 = 0x5642_0030;
/// /dev/vbvideo: the network: 0 = no network card found, 1 = switched off
/// (`nonet`, or a driver stopped its chip), 2 = a network card is in use.
/// VICE shows a notice without one (ADR 0034).
pub const VB_IOC_NET_STATE: u64 = 0x5642_0031;

const VB_EV_KEY: u8 = 1;
const VB_EV_RESTORE: u8 = 2;
const VB_EV_JOY: u8 = 3;
const VB_EV_HOSTKEY: u8 = 4;
const VB_EV_MOUSE: u8 = 5;
const VB_EV_MOUSEBUTTON: u8 = 6;
const VB_EV_WHEEL: u8 = 7;
/// VB_EV_HOSTKEY modifier bits (field b).
const VB_MOD_SHIFT: u8 = 0x01;
const VB_MOD_CTRL: u8 = 0x02;
const VB_MOD_ALT: u8 = 0x04;
const VB_MOD_ALTGR: u8 = 0x08;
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
        "/dev/iec0" if crate::usb::iec::present() => Dev::Iec,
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
    /// Settings menu open: keys as host keys (ADR 0019).
    ui: bool,
    symbolic: bool,
    layout: c64keymap::Layout,
    swap_pads: bool,
    /// Mouse events in C64 mode too (VICE emulates a C64 mouse), F5.
    c64_mouse: bool,
    /// Modifier keys held (VB_MOD_*), tracked in both modes.
    mods: u8,
    left_shift: bool,
    right_shift: bool,
    /// What each held key was mapped to when pressed: its release must undo
    /// exactly that, even if shift changed in between (symbolic mapping).
    held: [Option<c64keymap::Mapping>; 256],
}

static XLATE: Mutex<Translator> = Mutex::new(Translator {
    pending: VecDeque::new(),
    shift_lock: false,
    joy: [0; 2],
    ui: false,
    symbolic: false,
    layout: c64keymap::Layout::Us,
    swap_pads: false,
    c64_mouse: false,
    mods: 0,
    left_shift: false,
    right_shift: false,
    held: [None; 256],
});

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
    fn track_mods(&mut self, usage: u8, down: bool) {
        match usage {
            0xE1 => self.left_shift = down,
            0xE5 => self.right_shift = down,
            _ => {}
        }
        let bit = match usage {
            0xE0 | 0xE4 => VB_MOD_CTRL,
            0xE2 => VB_MOD_ALT,
            0xE6 => VB_MOD_ALTGR,
            _ => 0,
        };
        if down {
            self.mods |= bit;
        } else {
            self.mods &= !bit;
        }
        if self.left_shift || self.right_shift {
            self.mods |= VB_MOD_SHIFT;
        } else {
            self.mods &= !VB_MOD_SHIFT;
        }
    }

    /// The C64 mapping of a key press in the current mode.
    fn map(&self, usage: u8) -> Option<c64keymap::Mapping> {
        if self.symbolic {
            c64keymap::symbolic(self.layout, usage, self.mods & VB_MOD_SHIFT != 0, self.mods & VB_MOD_ALTGR != 0)
        } else {
            c64keymap::positional(usage)
        }
    }

    fn key(&mut self, usage: u8, down: bool) {
        self.track_mods(usage, down);
        if self.ui {
            let ch = if down {
                c64keymap::pc_char(self.layout, usage, self.mods & VB_MOD_SHIFT != 0, self.mods & VB_MOD_ALTGR != 0).map_or(0, |c| c as u32)
            } else {
                0
            };
            self.pending.push_back(VbEvent { ty: VB_EV_HOSTKEY, a: usage, b: self.mods, c: down as u8, value: ch });
            return;
        }
        // The release undoes what the press did, even if the shift state
        // (symbolic mapping) changed in between.
        let m = if down {
            let m = self.map(usage);
            self.held[usage as usize] = m;
            m
        } else {
            self.held[usage as usize].take()
        };
        match m {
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
            // A key the C64 doesn't have (VICE uses one as the menu key). Releases
            // of keys pressed in the other mode also end up here.
            None => self.pending.push_back(VbEvent { ty: VB_EV_HOSTKEY, a: usage, b: self.mods, c: down as u8, value: 0 }),
        }
    }

    fn translate(&mut self, e: Event) {
        match e {
            Event::Key { usage, down, .. } => self.key(usage, down),
            Event::Gamepad { pad, state, .. } => {
                // First pad: control port 2 (where most games read), second: port 1;
                // swapped on request.
                let first = if self.swap_pads { 1 } else { 2 };
                let port = if pad == 0 { first } else if pad == 1 { 3 - first } else { return };
                let bits = pad_bits(&state);
                if self.joy[port as usize - 1] != bits {
                    self.joy[port as usize - 1] = bits;
                    self.pending.push_back(VbEvent { ty: VB_EV_JOY, a: port, b: 0, c: 0, value: bits as u32 });
                }
            }
            Event::MouseMove { dx, dy, .. } if self.ui || self.c64_mouse => {
                let v = (dx.clamp(-32768, 32767) as u16 as u32) | ((dy.clamp(-32768, 32767) as u16 as u32) << 16);
                self.pending.push_back(VbEvent { ty: VB_EV_MOUSE, a: 0, b: 0, c: 0, value: v });
            }
            Event::MouseButton { button, down, .. } if self.ui || self.c64_mouse => {
                self.pending.push_back(VbEvent { ty: VB_EV_MOUSEBUTTON, a: button, b: 0, c: down as u8, value: 0 });
            }
            Event::MouseWheel { delta, .. } if self.ui || self.c64_mouse => {
                self.pending.push_back(VbEvent { ty: VB_EV_WHEEL, a: 0, b: 0, c: 0, value: delta as u32 });
            }
            _ => {}
        }
    }

    /// Switches between C64 and UI mode. Events of the old mode still queued
    /// are dropped; the reader clears its own state (C64 matrix) itself.
    fn set_ui(&mut self, ui: bool) {
        if self.ui != ui {
            self.ui = ui;
            self.pending.clear();
            self.held = [None; 256];
            // The pads' state is sent again in the new mode (0xFF never matches).
            self.joy = [0xFF; 2];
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
/// Present time (`now_ns`) of the first `FRAME_TIMES` frames (tests: the
/// frame timeline of a timed run).
pub const FRAME_TIMES: usize = 320;
pub static FRAME_NS: [core::sync::atomic::AtomicU64; FRAME_TIMES] = [const { core::sync::atomic::AtomicU64::new(0) }; FRAME_TIMES];
/// The most `fast_now_ns` (what VICE reads) was behind `now_ns` at a present.
pub static FAST_LAG_MAX_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Forget the frame statistics (tests).
pub fn reset_frame_stats() {
    use core::sync::atomic::Ordering::Relaxed;
    FRAMES.store(0, Relaxed);
    FIRST_FRAME_NS.store(0, Relaxed);
    LAST_FRAME_NS.store(0, Relaxed);
    FRAME50_NS.store(0, Relaxed);
    MAX_GAP_NS.store(0, Relaxed);
    MAX_GAP_FRAME.store(0, Relaxed);
    FAST_LAG_MAX_NS.store(0, Relaxed);
    for t in &FRAME_NS {
        t.store(0, Relaxed);
    }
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
    if let Some(t) = FRAME_NS.get(n as usize) {
        t.store(now, Relaxed);
    }
    FAST_LAG_MAX_NS.fetch_max(now.saturating_sub(crate::time::fast_now_ns()), Relaxed);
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

/// VB_IOC_NET_STATE's answer.
fn net_state() -> i64 {
    if crate::net::off_reason().is_some() {
        1
    } else if crate::net::stack::config().is_some() {
        2
    } else {
        0
    }
}

/// The time the drives took for the C64 since the last line in the log, and what had moved then.
static IEC_SPENT_NS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static IEC_MOVED: spin::Mutex<(u64, u64)> = spin::Mutex::new((0, 0));
static IEC_LINES: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// The log of the C64's use of a real drive: a line when a file is closed (how many bytes went
/// which way since the last line, and how long the drive took for them), and a line with the
/// last calls to the adapter when one fails. A missing drive is no failure, and neither is a
/// file that is not there.
fn iec_log(req: u64, device: u8, secondary: u8, t0: u64, failed: Option<iecbridge::Error>) {
    use core::sync::atomic::Ordering;
    let spent = IEC_SPENT_NS.fetch_add(crate::time::now_ns() - t0, Ordering::Relaxed) + crate::time::now_ns() - t0;
    let quiet = IEC_LINES.load(Ordering::Relaxed) >= 400;
    if let Some(e) = failed.filter(|e| !matches!(e, iecbridge::Error::NoDevice) && !quiet) {
        IEC_LINES.fetch_add(1, Ordering::Relaxed);
        crate::usb::iec::log_trace(&alloc::format!("the C64's call {} to drive {device}, channel {secondary}, failed ({e:?})", req & 0xff));
    }
    if req != VB_IOC_IEC_CLOSE || quiet {
        return;
    }
    let Some(s) = crate::usb::iec::direct_stats() else { return };
    let mut moved = IEC_MOVED.lock();
    let (from, to) = (s.given - moved.0.min(s.given), s.sent - moved.1.min(s.sent));
    *moved = (s.given, s.sent);
    drop(moved);
    IEC_SPENT_NS.store(0, Ordering::Relaxed);
    if from + to > 0 {
        IEC_LINES.fetch_add(1, Ordering::Relaxed);
        let ms = (spent / 1_000_000).max(1);
        crate::kprintln!(
            "iec: drive {device}, channel {secondary} closed: {from} bytes from the drive and {to} to it since the last such line, the drive took {ms} ms for them ({} bytes a second); {} files opened again after lost bytes, {} reads lost, {} writes refused so far",
            (from + to) * 1000 / ms,
            s.again,
            s.lost,
            s.refused
        );
    }
}

/// One request on `/dev/iec0`. `ENXIO`: no drive answered. `ENODEV`: the
/// adapter is gone. `ETIMEDOUT`: the drive did not finish; the bus was reset.
/// `EBUSY`: the drive's disk is open as `/real/drive<n>.d64` (`fs/realfs.rs`);
/// a reset of the bus is refused while any is, and everything but `INFO` while one is read
/// the fast way (`usb::iec::bus_taken`).
fn iec(req: u64, arg: u64) -> R {
    use crate::usb::iec::{MAX_IO, any_claimed, bus_taken, claimed, with_direct};
    use iecbridge::direct::Direct;
    use iecbridge::{Bridge, Error, Kind};
    let (device, secondary) = (arg as u8 & 0x1f, (arg >> 8) as u8 & 0x0f);
    let addresses = matches!(req, VB_IOC_IEC_LISTEN | VB_IOC_IEC_TALK | VB_IOC_IEC_OPEN | VB_IOC_IEC_CLOSE);
    if (addresses && claimed(device)) || (req == VB_IOC_IEC_RESET && any_claimed()) || (req != VB_IOC_IEC_INFO && bus_taken()) {
        return Err(EBUSY);
    }
    let mut data = alloc::vec::Vec::new();
    // User memory is read before and written after the call: the adapter is
    // not held while a fault is handled.
    let buf = match req {
        VB_IOC_IEC_WRITE | VB_IOC_IEC_READ => {
            let [buf, len] = get::<[u64; 2]>(arg)?;
            let len = (len as usize).min(MAX_IO);
            if req == VB_IOC_IEC_WRITE {
                data.extend_from_slice(ubuf(buf, len as u64)?);
            } else {
                ubuf_mut(buf, len as u64)?;
                data.resize(len, 0);
            }
            buf
        }
        _ => 0,
    };
    let mut info = None;
    // The C64's calls go through `iecbridge::direct`: it collects the bytes VICE sends one by
    // one and fetches ahead what the drive sends (ADR 0086).
    let t0 = crate::time::now_ns();
    let r = with_direct(|d: &mut Direct, b: &mut dyn Bridge| -> Result<i64, Error> {
        let r = match req {
            VB_IOC_IEC_INFO => {
                info = Some(b.info());
                Ok(0)
            }
            VB_IOC_IEC_LISTEN => d.listen(b, device, secondary).map(|_| 0),
            VB_IOC_IEC_TALK => d.talk(b, device, secondary).map(|_| 0),
            VB_IOC_IEC_OPEN => d.open(b, device, secondary).map(|_| 0),
            VB_IOC_IEC_CLOSE => d.close(b, device, secondary).map(|_| 0),
            VB_IOC_IEC_UNLISTEN => d.unlisten(b).map(|_| 0),
            VB_IOC_IEC_UNTALK => d.untalk(b).map(|_| 0),
            VB_IOC_IEC_WRITE => d.write(b, &data).map(|n| n as i64),
            VB_IOC_IEC_READ => d.read(b, &mut data).map(|n| n as i64),
            VB_IOC_IEC_EOI => d.eoi(b).map(|e| e as i64),
            VB_IOC_IEC_RESET => d.reset(b).map(|_| 0),
            _ => Err(Error::Protocol),
        };
        // A drive that never finished: the adapter has reset the bus, nothing is open any more.
        if r == Err(Error::Timeout) {
            d.forget();
        }
        r
    });
    iec_log(req, device, secondary, t0, r.as_ref().and_then(|r| r.as_ref().err().copied()));
    let n = match r {
        None | Some(Err(Error::Gone)) => return Err(ENODEV),
        Some(Err(Error::Protocol)) if !(VB_IOC_IEC_INFO..=VB_IOC_IEC_RESET).contains(&req) => return Err(ENOTTY),
        Some(Err(Error::NoDevice)) => return Err(ENXIO),
        Some(Err(Error::Timeout)) => return Err(ETIMEDOUT),
        Some(Err(_)) => return Err(EIO),
        Some(Ok(n)) => n,
    };
    if req == VB_IOC_IEC_READ {
        ubuf_mut(buf, n as u64)?.copy_from_slice(&data[..n as usize]);
    }
    if let Some(i) = info {
        let kind = match i.kind {
            Kind::Xum1541 => 1u8,
            Kind::Xu1541 => 2,
        };
        put(arg, [kind, i.firmware.0, i.firmware.1, i.drive_seen as u8])?;
    }
    Ok(n)
}

pub fn ioctl(d: Dev, req: u64, arg: u64) -> R {
    match (d, req) {
        (Dev::Iec, _) => iec(req, arg),
        (Dev::Video, VB_IOC_PRESENT) => {
            let r = present(arg);
            after_present();
            r
        }
        (Dev::Video, VB_IOC_READY) => ready(arg),
        (Dev::Video, VB_IOC_KLOG) => {
            let [buf, len] = get::<[u64; 2]>(arg)?;
            let text = crate::serial::history();
            let n = text.len().min(len as usize);
            ubuf_mut(buf, n as u64)?.copy_from_slice(&text[text.len() - n..]);
            Ok(n as i64)
        }
        (Dev::Video, VB_IOC_NET_STATE) => Ok(net_state()),
        (Dev::Input, VB_IOC_INPUT_MODE) => {
            XLATE.lock().set_ui(arg != 0);
            Ok(0)
        }
        (Dev::Input, VB_IOC_KEYMAP) => {
            let mut x = XLATE.lock();
            x.symbolic = arg & 1 != 0;
            x.layout = if (arg >> 8) & 0xFF == 1 { c64keymap::Layout::German } else { c64keymap::Layout::Us };
            Ok(0)
        }
        (Dev::Input, VB_IOC_JOYMAP) => {
            XLATE.lock().swap_pads = arg & 1 != 0;
            Ok(0)
        }
        (Dev::Input, VB_IOC_MOUSE) => {
            XLATE.lock().c64_mouse = arg & 1 != 0;
            Ok(0)
        }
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
        (Dev::Audio, VB_IOC_AUDIO_VOLUME | VB_IOC_AUDIO_MUTE | VB_IOC_AUDIO_OUTPUT) => {
            let s = crate::audio::settings();
            let key = s.only.map_or(0, |(cad, pin)| (cad as u32) << 8 | pin as u32);
            let (volume, mute, key) = match req {
                VB_IOC_AUDIO_VOLUME if arg <= 100 => (arg as u8, s.mute, key),
                VB_IOC_AUDIO_MUTE => (s.volume, arg != 0, key),
                VB_IOC_AUDIO_OUTPUT if arg <= 0xFFFF => (s.volume, s.mute, arg as u32),
                _ => return Err(EINVAL),
            };
            crate::audio::set_output_settings(volume, mute, key).map_err(|_| EIO)?;
            Ok(0)
        }
        (Dev::Audio, VB_IOC_AUDIO_OUTPUT_INFO) => {
            let outs = crate::audio::outputs();
            let o = outs.get(arg as usize).ok_or(ENOENT)?;
            let device = match o.device {
                ::hda::Device::LineOut => 0,
                ::hda::Device::Speaker => 1,
                _ => 2,
            };
            Ok((o.key | device << 16) as i64)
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
