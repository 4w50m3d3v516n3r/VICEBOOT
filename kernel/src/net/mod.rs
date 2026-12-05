//! Network (Phase 7, ADR 0016): Ethernet drivers behind one `NetDevice`
//! trait, smoltcp on top (`stack`), and a small kernel socket API (`tcp`)
//! that the Phase 8 syscalls will wrap.
//!
//! Everything is polled: drivers expose `send`/`recv`, and the stack is
//! polled from the 1 kHz timer tick (and by any socket call).

pub mod e1000;
pub mod r8169;
pub mod rtl8139;
pub mod rxtest;
pub mod stack;
pub mod tcp;
pub mod udp;
pub mod virtio;

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;

use spin::Mutex;

use crate::kprintln;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    /// No free transmit slot right now (try again after a poll).
    Busy,
    /// Frame larger than the device takes.
    TooBig,
    Device,
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            NetError::Busy => "transmit queue full",
            NetError::TooBig => "frame too big",
            NetError::Device => "device error",
        })
    }
}

/// An Ethernet device. Frames are whole Ethernet frames without the FCS.
pub trait NetDevice: Send + Sync {
    /// "virtio0", "e1000-0", ...
    fn name(&self) -> &str;
    /// Chip or device model for the log.
    fn model(&self) -> &str;
    fn mac(&self) -> [u8; 6];
    fn link_up(&self) -> bool;
    fn send(&self, frame: &[u8]) -> Result<(), NetError>;
    /// One received frame into `buf` (at least 1514 bytes), if there is one.
    fn recv(&self, buf: &mut [u8]) -> Option<usize>;
    /// Driver state for the log (counters, registers); empty if none.
    /// Full restarts the driver did on its own (new rings): the stack then
    /// restarts DHCP if it has no address.
    fn restarts(&self) -> u32 {
        0
    }
    fn diag(&self) -> alloc::string::String {
        alloc::string::String::new()
    }
}

/// Largest frame we send or accept (no jumbo frames).
pub const MTU_FRAME: usize = 1514;

static DEVICES: Mutex<Vec<Arc<dyn NetDevice>>> = Mutex::new(Vec::new());

pub fn register(d: Arc<dyn NetDevice>) {
    DEVICES.lock().push(d);
}

pub fn devices() -> Vec<Arc<dyn NetDevice>> {
    DEVICES.lock().clone()
}

pub fn mac_text(m: [u8; 6]) -> alloc::string::String {
    alloc::format!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5])
}

/// Why the network is off (`nonet`, or a driver stopped a chip that wrote
/// outside its memory); None while it is on.
static OFF: spin::Mutex<Option<alloc::string::String>> = spin::Mutex::new(None);

/// Marks the network as off and logs why (System info and the Network menu
/// show the reason).
pub fn set_off(why: &str) {
    if let Some(mut g) = OFF.try_lock() {
        *g = Some(why.into());
    }
    kprintln!("net: off: {why}");
    crate::logsave::request();
}

pub fn off_reason() -> Option<alloc::string::String> {
    OFF.try_lock().and_then(|g| g.clone())
}

/// Finds the network chips, then starts the IP stack on the first one with a
/// link (DHCP in the background; nothing here waits for the network).
/// `nonet` on the command line: no chip is touched at all.
pub fn init() {
    if crate::boot::cmdline_has("nonet") {
        set_off("nonet on the command line (no network chip touched)");
        return;
    }
    virtio::init();
    e1000::init();
    rtl8139::init();
    r8169::init();
    crate::usb::cdc_net::attach_all();
    stack::init();
}

/// Timer tick (boot CPU, 1 kHz).
pub fn poll() {
    stack::poll_from_tick();
    // Receive diagnostics and the variant matrix (ADR 0025 addendum 8).
    r8169::poll();
}

pub fn report() {
    let off = off_reason();
    let devs = devices();
    if devs.is_empty() && off.is_none() {
        kprintln!("net: no supported network device");
    }
    for d in &devs {
        kprintln!("net.dev: {} \"{}\" mac {} link {}", d.name(), d.model(), mac_text(d.mac()), if d.link_up() { "up" } else { "down" });
        let diag = d.diag();
        if !diag.is_empty() {
            kprintln!("net.diag: {}: {diag}", d.name());
        }
    }
    if !devs.is_empty() || off.is_none() {
        stack::report();
    }
    // Last, so it is the newest "net.ip:" line ("net.ip: <device> <state>":
    // the Network menu shows the state).
    if let Some(why) = off {
        kprintln!("net.ip: - off ({why})");
    }
}
