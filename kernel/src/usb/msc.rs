//! USB mass storage (Phase 4b): Bulk-Only Transport (USB MSC BOT 1.0) with the
//! SCSI transparent command set, the protocol of practically every USB stick,
//! card reader and USB-SATA adapter. (UAS-only devices also offer BOT as
//! alternate setting 0, which is what we use.)
//!
//! - Interface class 08, subclass 06 (SCSI), protocol 50 (BOT); every LUN that
//!   reports a medium becomes a block device `usb<ctrl>.s<slot>.l<lun>`.
//! - READ/WRITE(10), or (16) above 2^32 blocks; SYNCHRONIZE CACHE for flush.
//! - Errors: STALL → clear halt and read the status; phase error or a lost
//!   status → Bulk-Only reset recovery. Each command is retried once.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use spin::Mutex;

use super::desc::{EndpointDesc, InterfaceDesc};
use super::xhci::{CC_STALL, Controller, UsbError};
use crate::block::{self, BlockDevice, BlockError, check};
use crate::dma::DmaBuf;
use crate::{kprintln, time};

const DATA: usize = 64 * 1024;
const CBW_SIG: u32 = 0x4342_5355;
const CSW_SIG: u32 = 0x5342_5355;
const TIMEOUT_MS: u64 = 10_000;

struct Transport {
    c: &'static Controller,
    slot: u8,
    iface: u8,
    ep_in: EndpointDesc,
    ep_out: EndpointDesc,
    /// CBW at 0, CSW at 512.
    small: DmaBuf,
    /// 64 KiB, 64 KiB-aligned (one TRB per transfer).
    data: DmaBuf,
    tag: u32,
}

#[derive(Debug)]
enum Fail {
    Usb(UsbError),
    /// CSW status 1: the command failed; ask REQUEST SENSE why.
    Check,
    /// CSW invalid or status 2.
    Phase,
}

impl From<UsbError> for Fail {
    fn from(e: UsbError) -> Fail {
        Fail::Usb(e)
    }
}

fn dci(ep: &EndpointDesc) -> u8 {
    ep.number() * 2 + ep.is_in() as u8
}

impl Transport {
    /// One BOT command. `len` bytes of data in `self.data` (IN: filled by the
    /// device; OUT: prepared by the caller). Returns bytes transferred.
    fn command(&mut self, lun: u8, cb: &[u8], len: usize, data_in: bool) -> Result<usize, Fail> {
        self.tag = self.tag.wrapping_add(1);
        let mut cbw = [0u8; 31];
        cbw[0..4].copy_from_slice(&CBW_SIG.to_le_bytes());
        cbw[4..8].copy_from_slice(&self.tag.to_le_bytes());
        cbw[8..12].copy_from_slice(&(len as u32).to_le_bytes());
        cbw[12] = if data_in { 0x80 } else { 0 };
        cbw[13] = lun;
        cbw[14] = cb.len() as u8;
        cbw[15..15 + cb.len()].copy_from_slice(cb);
        // SAFETY: `small` is a 4 KiB buffer.
        unsafe { core::ptr::copy_nonoverlapping(cbw.as_ptr(), self.small.virt(), 31) };
        self.c.bulk(self.slot, dci(&self.ep_out), self.small.phys(), 31, TIMEOUT_MS)?;
        let mut done = 0;
        if len > 0 {
            let ep = if data_in { self.ep_in } else { self.ep_out };
            match self.c.bulk(self.slot, dci(&ep), self.data.phys(), len, TIMEOUT_MS) {
                Ok(n) => done = n,
                Err(UsbError::Completion(CC_STALL)) => self.c.clear_halt(self.slot, dci(&ep), ep.address)?,
                Err(e) => return Err(e.into()),
            }
        }
        // Status; a STALL here is cleared and the CSW read again (BOT 6.7.2).
        let csw_phys = self.small.phys() + 512;
        let r = match self.c.bulk(self.slot, dci(&self.ep_in), csw_phys, 13, TIMEOUT_MS) {
            Err(UsbError::Completion(CC_STALL)) => {
                self.c.clear_halt(self.slot, dci(&self.ep_in), self.ep_in.address)?;
                self.c.bulk(self.slot, dci(&self.ep_in), csw_phys, 13, TIMEOUT_MS)
            }
            r => r,
        };
        if r? != 13 {
            return Err(Fail::Phase);
        }
        let csw = &self.small.as_slice()[512..525];
        let sig = u32::from_le_bytes(csw[0..4].try_into().unwrap());
        let tag = u32::from_le_bytes(csw[4..8].try_into().unwrap());
        if sig != CSW_SIG || tag != self.tag {
            return Err(Fail::Phase);
        }
        match csw[12] {
            0 => Ok(done),
            1 => Err(Fail::Check),
            _ => Err(Fail::Phase),
        }
    }

    /// Bulk-Only Mass Storage Reset + clear both halts (BOT 5.3.4).
    fn reset_recovery(&mut self) {
        let _ = self.c.control(self.slot, 0x21, 0xFF, 0, self.iface as u16, None, true);
        let (i, o) = (self.ep_in, self.ep_out);
        let _ = self.c.clear_halt(self.slot, dci(&i), i.address);
        let _ = self.c.clear_halt(self.slot, dci(&o), o.address);
    }

    /// Sense key, ASC, ASCQ of the last failed command.
    fn sense(&mut self, lun: u8) -> Option<(u8, u8, u8)> {
        let n = self.command(lun, &[0x03, 0, 0, 0, 18, 0], 18, true).ok()?;
        let d = self.data.as_slice();
        (n >= 14).then(|| (d[2] & 0x0F, d[12], d[13]))
    }

    /// A command with one retry; a failure is logged with its sense data.
    fn run(&mut self, name: &str, lun: u8, cb: &[u8], len: usize, data_in: bool) -> Result<usize, BlockError> {
        let mut last = None;
        for _ in 0..2 {
            match self.command(lun, cb, len, data_in) {
                Ok(n) => return Ok(n),
                Err(Fail::Check) => {
                    let s = self.sense(lun);
                    last = Some(format!("sense {s:x?}"));
                    // Unit attention (medium changed / power on): just retry.
                    if s.is_some_and(|s| s.0 == 6) {
                        continue;
                    }
                    break;
                }
                Err(Fail::Phase) => {
                    last = Some("phase error".into());
                    self.reset_recovery();
                }
                Err(Fail::Usb(e)) => {
                    last = Some(format!("{e:?}"));
                    self.reset_recovery();
                }
            }
        }
        kprintln!("usb.msc: {name}: SCSI {:#04x} failed: {}", cb[0], last.unwrap_or_default());
        Err(BlockError::Device)
    }
}

pub struct Lun {
    name: String,
    model: String,
    lun: u8,
    block_size: usize,
    blocks: u64,
    t: Arc<Mutex<Transport>>,
}

impl Lun {
    fn rw(&self, lba: u64, mut read: Option<&mut [u8]>, write: Option<&[u8]>) -> block::Result<()> {
        let len = read.as_ref().map(|b| b.len()).or(write.map(|b| b.len())).unwrap_or(0);
        check(self, lba, len)?;
        let mut t = self.t.lock();
        let max = DATA / self.block_size;
        let mut done = 0;
        while done < len {
            let n = ((len - done) / self.block_size).min(max);
            let bytes = n * self.block_size;
            let at = lba + (done / self.block_size) as u64;
            let wr = write.is_some();
            let cb: Vec<u8> = if self.blocks > u32::MAX as u64 {
                let mut c = alloc::vec![if wr { 0x8A } else { 0x88 }, 0];
                c.extend_from_slice(&at.to_be_bytes());
                c.extend_from_slice(&(n as u32).to_be_bytes());
                c.extend_from_slice(&[0, 0]);
                c
            } else {
                let mut c = alloc::vec![if wr { 0x2A } else { 0x28 }, 0];
                c.extend_from_slice(&(at as u32).to_be_bytes());
                c.push(0);
                c.extend_from_slice(&(n as u16).to_be_bytes());
                c.push(0);
                c
            };
            if let Some(w) = write {
                // SAFETY: bytes <= DATA.
                unsafe { core::ptr::copy_nonoverlapping(w[done..].as_ptr(), t.data.virt(), bytes) };
            }
            let got = t.run(&self.name, self.lun, &cb, bytes, !wr)?;
            if got != bytes {
                kprintln!("usb.msc: {}: short transfer {got} of {bytes} at LBA {at}", self.name);
                return Err(BlockError::Device);
            }
            if let Some(r) = read.as_deref_mut() {
                r[done..done + bytes].copy_from_slice(&t.data.as_slice()[..bytes]);
            }
            done += bytes;
        }
        Ok(())
    }
}

impl BlockDevice for Lun {
    fn name(&self) -> &str {
        &self.name
    }
    fn model(&self) -> &str {
        &self.model
    }
    fn block_size(&self) -> usize {
        self.block_size
    }
    fn blocks(&self) -> u64 {
        self.blocks
    }
    fn read(&self, lba: u64, buf: &mut [u8]) -> block::Result<()> {
        self.rw(lba, Some(buf), None)
    }
    fn write(&self, lba: u64, buf: &[u8]) -> block::Result<()> {
        self.rw(lba, None, Some(buf))
    }
    fn flush(&self) -> block::Result<()> {
        let mut t = self.t.lock();
        match t.command(self.lun, &[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0, false) {
            Ok(_) => Ok(()),
            // Many sticks have no write cache and reject the command: nothing to flush.
            Err(Fail::Check) if t.sense(self.lun).is_some_and(|s| s.0 == 5) => Ok(()),
            Err(_) => t.run(&self.name, self.lun, &[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0, false).map(|_| ()),
        }
    }
}

fn be32(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes(b[o..o + 4].try_into().unwrap())
}

fn attach(ci: usize, c: &'static Controller, slot: u8, itf: &InterfaceDesc) -> Result<(), String> {
    let ep_in = itf.endpoints.iter().find(|e| e.kind == 2 && e.is_in()).copied().ok_or("no bulk IN endpoint")?;
    let ep_out = itf.endpoints.iter().find(|e| e.kind == 2 && !e.is_in()).copied().ok_or("no bulk OUT endpoint")?;
    c.configure_bulk(slot, &[&ep_in, &ep_out]).map_err(|e| format!("configure endpoints: {e:?}"))?;
    let below_4g = c.below_4g();
    let small = DmaBuf::new(4096, 4096, below_4g).ok_or("no memory")?;
    let data = DmaBuf::new(DATA, DATA as u64, below_4g).ok_or("no memory")?;
    // GET MAX LUN; devices with one LUN may STALL it.
    let mut ml = [0u8; 1];
    let max_lun = match c.control(slot, 0xA1, 0xFE, 0, itf.number as u16, Some(&mut ml), false) {
        Ok(_) => ml[0].min(15),
        Err(_) => 0,
    };
    let t = Arc::new(Mutex::new(Transport { c, slot, iface: itf.number, ep_in, ep_out, small, data, tag: 0 }));
    for lun in 0..=max_lun {
        let name = format!("usb{ci}.s{slot}.l{lun}");
        let mut tr = t.lock();
        // INQUIRY: peripheral type 0 (disk) only.
        let n = tr.run(&name, lun, &[0x12, 0, 0, 0, 36, 0], 36, true).map_err(|e| format!("{name}: INQUIRY: {e}"))?;
        let d = tr.data.as_slice();
        if n < 36 || d[0] & 0x1F != 0 {
            kprintln!("usb.msc: {name}: peripheral type {:#x}, not a disk", d[0] & 0x1F);
            continue;
        }
        let model = format!(
            "{} {}",
            core::str::from_utf8(&d[8..16]).unwrap_or("?").trim(),
            core::str::from_utf8(&d[16..32]).unwrap_or("?").trim()
        );
        // TEST UNIT READY until the medium is ready (sticks report "becoming
        // ready" / unit attention for a moment after power-on).
        let end = time::now_ns() + 5_000_000_000;
        let ready = loop {
            match tr.command(lun, &[0, 0, 0, 0, 0, 0], 0, false) {
                Ok(_) => break true,
                Err(Fail::Check) => {
                    let s = tr.sense(lun);
                    if s.is_some_and(|s| s.0 == 2 && s.1 == 0x3A) {
                        break false; // no medium (empty card reader slot)
                    }
                }
                Err(_) => tr.reset_recovery(),
            }
            if time::now_ns() > end {
                break false;
            }
            time::busy_wait_us(50_000);
        };
        if !ready {
            kprintln!("usb.msc: {name}: \"{model}\": no medium / not ready");
            continue;
        }
        tr.run(&name, lun, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true).map_err(|e| format!("{name}: READ CAPACITY: {e}"))?;
        let d = tr.data.as_slice();
        let (mut last, mut bs) = (be32(d, 0) as u64, be32(d, 4) as usize);
        if last == 0xFFFF_FFFF {
            let mut cb = [0u8; 16];
            cb[0] = 0x9E;
            cb[1] = 0x10;
            cb[13] = 32;
            tr.run(&name, lun, &cb, 32, true).map_err(|e| format!("{name}: READ CAPACITY(16): {e}"))?;
            let d = tr.data.as_slice();
            last = u64::from_be_bytes(d[0..8].try_into().unwrap());
            bs = be32(d, 8) as usize;
        }
        drop(tr);
        if !(512..=4096).contains(&bs) || !bs.is_power_of_two() {
            kprintln!("usb.msc: {name}: unsupported block size {bs}");
            continue;
        }
        kprintln!("usb.msc: {name}: \"{model}\" LUN {lun} of {}", max_lun + 1);
        block::register(Arc::new(Lun { name, model, lun, block_size: bs, blocks: last + 1, t: t.clone() }));
    }
    Ok(())
}

/// Attach every mass-storage interface (called from `block::init`).
pub fn attach_all() {
    for (ci, c) in super::controllers().iter().enumerate() {
        let devices = c.devices.lock().clone();
        for d in devices {
            for itf in &d.config.interfaces {
                if itf.class != 0x08 || itf.alternate != 0 {
                    continue;
                }
                if itf.subclass != 0x06 || itf.protocol != 0x50 {
                    kprintln!(
                        "usb.msc: slot {} interface {}: subclass {:#x} protocol {:#x} not supported (only SCSI over Bulk-Only)",
                        d.slot,
                        itf.number,
                        itf.subclass,
                        itf.protocol
                    );
                    continue;
                }
                if let Err(e) = attach(ci, c, d.slot, itf) {
                    kprintln!("usb.msc: slot {} interface {}: {e}", d.slot, itf.number);
                }
            }
        }
    }
}
