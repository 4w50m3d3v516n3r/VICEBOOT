//! USB Ethernet, CDC ECM (Phase 7d, ADR 0016): the USB class for Ethernet
//! adapters (USB CDC ECM 1.2). A "works everywhere" network path: any PC
//! with a USB port and a CDC adapter gets a network.
//!
//! - The control interface (class 02, subclass 06) carries the MAC address as a
//!   string descriptor; the data interface (class 0A) has its bulk endpoints in
//!   alternate setting 1 (setting 0 has none: "no traffic").
//! - Frames go as single bulk transfers (one Ethernet frame each; a frame whose
//!   length is a multiple of the max packet size is ended by a zero-length
//!   packet). Receive keeps 4 bulk-IN transfers pending; transmit uses 8 slots.
//! - The link is reported as up (the interrupt endpoint's connection
//!   notifications are not read yet).
//!
//! NCM (subclass 0D, needs NTB framing) and the vendor protocols of the
//! RTL8152/8153 and AX88179 chips are open items (ADR 0016).

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use spin::Mutex;

use super::desc::EndpointDesc;
use super::xhci::Controller;
use crate::dma::DmaBuf;
use crate::kprintln;
use crate::net::{self, MTU_FRAME, NetDevice, NetError};

const SLOT: usize = 2048;
const RX_PENDING: usize = 4;
const TX_SLOTS: usize = 8;

struct State {
    rx_buf: DmaBuf,
    /// (ticket, slot) of the pending receive transfers, oldest first.
    rx: VecDeque<(u64, usize)>,
    tx_buf: DmaBuf,
    /// Pending transmit ticket per slot (with its length), if any.
    tx: [Option<(u64, usize)>; TX_SLOTS],
    tx_next: usize,
    rx_errors: u64,
}

pub struct CdcEcm {
    name: String,
    model: String,
    c: &'static Controller,
    slot: u8,
    ep_in: EndpointDesc,
    ep_out: EndpointDesc,
    mac: [u8; 6],
    st: Mutex<State>,
}

fn dci(ep: &EndpointDesc) -> u8 {
    ep.number() * 2 + ep.is_in() as u8
}

impl CdcEcm {
    fn submit_rx(&self, st: &mut State, i: usize) {
        match self.c.bulk_submit(self.slot, dci(&self.ep_in), st.rx_buf.phys() + (i * SLOT) as u64, SLOT) {
            Ok(t) => st.rx.push_back((t, i)),
            Err(e) => kprintln!("usb.net: {}: receive submit: {e:?}", self.name),
        }
    }
}

impl NetDevice for CdcEcm {
    fn name(&self) -> &str {
        &self.name
    }
    fn model(&self) -> &str {
        &self.model
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn link_up(&self) -> bool {
        true
    }
    fn send(&self, frame: &[u8]) -> Result<(), NetError> {
        if frame.len() > MTU_FRAME {
            return Err(NetError::TooBig);
        }
        let mut st = self.st.lock();
        let i = st.tx_next;
        if let Some((t, len)) = st.tx[i] {
            match self.c.bulk_poll(t, len) {
                None => return Err(NetError::Busy),
                Some(_) => st.tx[i] = None,
            }
        }
        // SAFETY: slot i owns SLOT bytes.
        unsafe { core::ptr::copy_nonoverlapping(frame.as_ptr(), st.tx_buf.virt().add(i * SLOT), frame.len()) };
        let phys = st.tx_buf.phys() + (i * SLOT) as u64;
        let t = self.c.bulk_submit(self.slot, dci(&self.ep_out), phys, frame.len()).map_err(|_| NetError::Device)?;
        let mps = (self.ep_out.max_packet & 0x7FF) as usize;
        if mps > 0 && frame.len().is_multiple_of(mps) {
            // End the transfer with a zero-length packet (CDC: a full last packet
            // would otherwise run into the next frame).
            let _ = self.c.bulk_submit(self.slot, dci(&self.ep_out), phys, 0);
        }
        st.tx[i] = Some((t, frame.len()));
        st.tx_next = (i + 1) % TX_SLOTS;
        Ok(())
    }
    fn recv(&self, buf: &mut [u8]) -> Option<usize> {
        let mut st = self.st.lock();
        let &(t, i) = st.rx.front()?;
        let r = self.c.bulk_poll(t, SLOT)?;
        st.rx.pop_front();
        let n = match r {
            Ok(n) => n.min(buf.len()),
            Err(_) => {
                st.rx_errors += 1;
                0
            }
        };
        // SAFETY: the device wrote n bytes into slot i.
        unsafe { core::ptr::copy_nonoverlapping(st.rx_buf.virt().add(i * SLOT), buf.as_mut_ptr(), n) };
        self.submit_rx(&mut st, i);
        if n >= 14 { Some(n) } else { None }
    }
}

fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let s = s.trim();
    if s.len() != 12 {
        return None;
    }
    let mut m = [0u8; 6];
    for (i, b) in m.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(m)
}

fn attach(ci: usize, c: &'static Controller, dev: &super::xhci::UsbDevice, n: usize) -> Result<Option<CdcEcm>, String> {
    let itfs = &dev.config.interfaces;
    let Some(ctrl) = itfs.iter().find(|i| i.class == 0x02 && i.subclass == 0x06) else { return Ok(None) };
    // The data interface: class 0A with bulk endpoints (in some alternate setting).
    let Some(data) = itfs.iter().find(|i| i.class == 0x0A && i.endpoints.iter().filter(|e| e.kind == 2).count() >= 2) else {
        return Err("no data interface with bulk endpoints".into());
    };
    let ep_in = data.endpoints.iter().find(|e| e.kind == 2 && e.is_in()).copied().ok_or("no bulk IN")?;
    let ep_out = data.endpoints.iter().find(|e| e.kind == 2 && !e.is_in()).copied().ok_or("no bulk OUT")?;
    let mac = ctrl.cdc_mac_string.and_then(|i| c.get_string(dev.slot, i)).and_then(|s| parse_mac(&s)).ok_or("no MAC address string")?;
    c.configure_bulk(dev.slot, &[&ep_in, &ep_out]).map_err(|e| format!("endpoints: {e:?}"))?;
    // SET_INTERFACE: the data interface's setting with the endpoints.
    c.control(dev.slot, 0x01, 11, data.alternate as u16, data.number as u16, None, true).map_err(|e| format!("SET_INTERFACE: {e:?}"))?;
    // SET_ETHERNET_PACKET_FILTER: directed | broadcast | all multicast.
    let _ = c.control(dev.slot, 0x21, 0x43, 0x0E, ctrl.number as u16, None, true);
    let below = c.below_4g();
    let rx_buf = DmaBuf::new(RX_PENDING * SLOT, 65536, below).ok_or("no memory")?;
    let tx_buf = DmaBuf::new(TX_SLOTS * SLOT, 65536, below).ok_or("no memory")?;
    let d = CdcEcm {
        name: format!("usbnet{n}"),
        model: format!("USB CDC-ECM \"{}\" (usb{ci} slot {})", dev.product.as_deref().unwrap_or("?"), dev.slot),
        c,
        slot: dev.slot,
        ep_in,
        ep_out,
        mac,
        st: Mutex::new(State { rx_buf, rx: VecDeque::new(), tx_buf, tx: [None; TX_SLOTS], tx_next: 0, rx_errors: 0 }),
    };
    {
        let mut st = d.st.lock();
        for i in 0..RX_PENDING {
            d.submit_rx(&mut st, i);
        }
    }
    Ok(Some(d))
}

/// Attaches every CDC ECM device (called from `net::init`).
pub fn attach_all() {
    let mut n = 0;
    for (ci, c) in super::controllers().iter().enumerate() {
        let devices: Vec<_> = c.devices.lock().clone();
        for d in devices {
            if d.config.interfaces.iter().any(|i| i.class == 0x02 && i.subclass == 0x0D) {
                kprintln!("usb.net: slot {}: CDC NCM adapter: not supported yet (ADR 0016)", d.slot);
            }
            match attach(ci, c, &d, n) {
                Ok(Some(x)) => {
                    net::register(Arc::new(x));
                    n += 1;
                }
                Ok(None) => {}
                Err(e) => kprintln!("usb.net: slot {}: {e}", d.slot),
            }
        }
    }
}
