//! AHCI (SATA) driver (Phase 4b), AHCI 1.3.1 + ATA8-ACS commands.
//!
//! - Every PCI function with class 01/06/01 (BAR5 = ABAR).
//! - Takes the HBA from the BIOS (BIOS/OS handoff), AHCI mode on, interrupts off.
//! - No HBA reset: the firmware has brought the links up (it read the boot
//!   disk with them), and a reset would cost up to a second per port for link
//!   renegotiation. Ports without an established link (`PxSSTS.DET != 3`) are
//!   skipped.
//! - One command slot per port, polled. Transfers go through a 64 KiB DMA
//!   bounce buffer (below 4 GiB if the HBA has no 64-bit addressing).
//! - ATA disks only (signature 0x101); ATAPI (CD/DVD) is reported and skipped.
//! - READ/WRITE DMA EXT + FLUSH CACHE EXT with LBA48, the 28-bit commands otherwise.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use spin::Mutex;

use super::{BlockDevice, BlockError, Result, check};
use crate::dma::DmaBuf;
use crate::memory::paging::map_mmio;
use crate::pci::{self, Bar};
use crate::{kprintln, time};

const BOUNCE: usize = 64 * 1024;

// Generic host control
const CAP: u64 = 0x00;
const GHC: u64 = 0x04;
const PI: u64 = 0x0C;
const VS: u64 = 0x10;
const CAP2: u64 = 0x24;
const BOHC: u64 = 0x28;
const GHC_AE: u32 = 1 << 31;
const GHC_IE: u32 = 1 << 1;

// Port registers (offsets inside the port's 0x80 block)
const PX_CLB: u64 = 0x00;
const PX_FB: u64 = 0x08;
const PX_IS: u64 = 0x10;
const PX_IE: u64 = 0x14;
const PX_CMD: u64 = 0x18;
const PX_TFD: u64 = 0x20;
const PX_SIG: u64 = 0x24;
const PX_SSTS: u64 = 0x28;
const PX_SERR: u64 = 0x30;
const PX_CI: u64 = 0x38;

const CMD_ST: u32 = 1 << 0;
const CMD_SUD: u32 = 1 << 1;
const CMD_POD: u32 = 1 << 2;
const CMD_FRE: u32 = 1 << 4;
const CMD_FR: u32 = 1 << 14;
const CMD_CR: u32 = 1 << 15;
const IS_TFES: u32 = 1 << 30;
const TFD_ERR: u32 = 1 << 0;
const TFD_DRQ: u32 = 1 << 3;
const TFD_BSY: u32 = 1 << 7;

const SIG_ATA: u32 = 0x0000_0101;
const SIG_ATAPI: u32 = 0xEB14_0101;

const ATA_IDENTIFY: u8 = 0xEC;
const ATA_READ_DMA_EXT: u8 = 0x25;
const ATA_WRITE_DMA_EXT: u8 = 0x35;
const ATA_READ_DMA: u8 = 0xC8;
const ATA_WRITE_DMA: u8 = 0xCA;
const ATA_FLUSH_EXT: u8 = 0xEA;
const ATA_FLUSH: u8 = 0xE7;

const IO_TIMEOUT_MS: u64 = 10_000;
/// How long powered ports get, together, to bring their links up.
const LINK_DEBOUNCE_MS: u64 = 100;

#[derive(Clone, Copy)]
struct Regs(u64);

impl Regs {
    fn r(&self, off: u64) -> u32 {
        // SAFETY: inside the mapped ABAR.
        unsafe { ((self.0 + off) as *const u32).read_volatile() }
    }
    fn w(&self, off: u64, v: u32) {
        // SAFETY: as above.
        unsafe { ((self.0 + off) as *mut u32).write_volatile(v) }
    }
}

fn wait(ms: u64, cond: impl Fn() -> bool) -> bool {
    let end = time::now_ns() + ms * 1_000_000;
    loop {
        if cond() {
            return true;
        }
        if time::now_ns() > end {
            return cond();
        }
        core::hint::spin_loop();
    }
}

struct PortState {
    /// The port whose command list and FIS area these are.
    port: Regs,
    /// Command list (1 KiB) at 0, received FIS (256 B) at 0x400, command table at 0x800.
    mem: DmaBuf,
    bounce: DmaBuf,
}

impl Drop for PortState {
    /// The HBA must not write into these pages once they are freed (it
    /// writes received FISes to PxFB as long as PxCMD.FRE is set; a freed
    /// page goes to the next allocation, e.g. a network ring): stop the
    /// port, then take the addresses away.
    fn drop(&mut self) {
        let p = self.port;
        stop_port(p);
        p.w(PX_CLB, 0);
        p.w(PX_CLB + 4, 0);
        p.w(PX_FB, 0);
        p.w(PX_FB + 4, 0);
    }
}

pub struct Disk {
    name: String,
    model: String,
    port: Regs,
    lba48: bool,
    block_size: usize,
    blocks: u64,
    state: Mutex<PortState>,
}

fn stop_port(p: Regs) -> bool {
    p.w(PX_CMD, p.r(PX_CMD) & !CMD_ST);
    let ok1 = wait(500, || p.r(PX_CMD) & CMD_CR == 0);
    p.w(PX_CMD, p.r(PX_CMD) & !CMD_FRE);
    let ok2 = wait(500, || p.r(PX_CMD) & CMD_FR == 0);
    ok1 && ok2
}

fn start_port(p: Regs) {
    wait(500, || p.r(PX_CMD) & CMD_CR == 0);
    p.w(PX_CMD, p.r(PX_CMD) | CMD_FRE | CMD_ST);
}

impl Disk {
    /// Runs one command in slot 0. `data`: bytes to transfer through the
    /// bounce buffer (already filled for writes).
    fn command(&self, st: &PortState, cmd: u8, lba: u64, count: u16, bytes: usize, write: bool) -> Result<()> {
        let p = self.port;
        let mem = &st.mem;
        // Command header 0.
        let flags = 5 | if write { 1 << 6 } else { 0 } | if bytes > 0 { 1 << 16 } else { 0 };
        mem.write_u32(0, flags);
        mem.write_u32(4, 0); // PRDBC
        mem.write_u64(8, mem.phys() + 0x800);
        mem.write_u64(16, 0);
        mem.write_u64(24, 0);
        // Command table: H2D register FIS.
        let fis = [
            0x27u8,
            0x80,
            cmd,
            0,
            lba as u8,
            (lba >> 8) as u8,
            (lba >> 16) as u8,
            if self.lba48 || cmd == ATA_IDENTIFY { 0x40 } else { 0x40 | ((lba >> 24) as u8 & 0x0F) },
            (lba >> 24) as u8,
            (lba >> 32) as u8,
            (lba >> 40) as u8,
            0,
            count as u8,
            (count >> 8) as u8,
            0,
            0,
        ];
        for (i, ch) in fis.chunks(4).enumerate() {
            mem.write_u32(0x800 + i * 4, u32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]));
        }
        mem.write_u32(0x810, 0);
        if bytes > 0 {
            // PRDT entry 0 (table + 0x80).
            mem.write_u64(0x880, st.bounce.phys());
            mem.write_u32(0x888, 0);
            mem.write_u32(0x88C, (bytes as u32 - 1) & 0x3F_FFFF);
        }
        p.w(PX_IS, u32::MAX);
        if !wait(1000, || p.r(PX_TFD) & (TFD_BSY | TFD_DRQ) == 0) {
            return Err(self.recover("busy before command"));
        }
        p.w(PX_CI, 1);
        let done = wait(IO_TIMEOUT_MS, || p.r(PX_CI) & 1 == 0 || p.r(PX_IS) & IS_TFES != 0);
        if !done {
            return Err(self.recover_err(BlockError::Timeout, "timeout"));
        }
        if p.r(PX_IS) & IS_TFES != 0 || p.r(PX_TFD) & TFD_ERR != 0 {
            let tfd = p.r(PX_TFD);
            kprintln!("ahci: {}: command {cmd:#04x} LBA {lba} failed, TFD {tfd:#x}", self.name);
            return Err(self.recover("task file error"));
        }
        Ok(())
    }

    fn recover(&self, why: &str) -> BlockError {
        self.recover_err(BlockError::Device, why)
    }

    /// After an error: restart the port so the next command can run.
    fn recover_err(&self, e: BlockError, why: &str) -> BlockError {
        let p = self.port;
        kprintln!("ahci: {}: {why}; restarting the port (SERR {:#x})", self.name, p.r(PX_SERR));
        stop_port(p);
        p.w(PX_SERR, u32::MAX);
        p.w(PX_IS, u32::MAX);
        start_port(p);
        e
    }

    fn rw(&self, lba: u64, read: Option<&mut [u8]>, write: Option<&[u8]>) -> Result<()> {
        let len = read.as_ref().map(|b| b.len()).or(write.map(|b| b.len())).unwrap_or(0);
        check(self, lba, len)?;
        let st = self.state.lock();
        let per = BOUNCE / self.block_size;
        let max = if self.lba48 { per.min(65535) } else { per.min(255) };
        let mut done = 0usize;
        let (mut rbuf, wbuf) = (read, write);
        while done < len {
            let n = ((len - done) / self.block_size).min(max);
            let bytes = n * self.block_size;
            let at = lba + (done / self.block_size) as u64;
            if let Some(w) = wbuf {
                // SAFETY: the bounce buffer is BOUNCE bytes, bytes <= BOUNCE.
                unsafe { core::ptr::copy_nonoverlapping(w[done..].as_ptr(), st.bounce.virt(), bytes) };
                let cmd = if self.lba48 { ATA_WRITE_DMA_EXT } else { ATA_WRITE_DMA };
                self.command(&st, cmd, at, n as u16, bytes, true)?;
            } else if let Some(r) = rbuf.as_deref_mut() {
                let cmd = if self.lba48 { ATA_READ_DMA_EXT } else { ATA_READ_DMA };
                self.command(&st, cmd, at, n as u16, bytes, false)?;
                r[done..done + bytes].copy_from_slice(&st.bounce.as_slice()[..bytes]);
            }
            done += bytes;
        }
        Ok(())
    }
}

impl BlockDevice for Disk {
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
    fn read(&self, lba: u64, buf: &mut [u8]) -> Result<()> {
        self.rw(lba, Some(buf), None)
    }
    fn write(&self, lba: u64, buf: &[u8]) -> Result<()> {
        self.rw(lba, None, Some(buf))
    }
    fn flush(&self) -> Result<()> {
        let st = self.state.lock();
        self.command(&st, if self.lba48 { ATA_FLUSH_EXT } else { ATA_FLUSH }, 0, 0, 0, false)
    }
}

/// ATA strings: byte-swapped words, space padded.
fn ata_string(id: &[u8], words: core::ops::Range<usize>) -> String {
    let mut s = String::new();
    for w in words {
        for b in [id[w * 2 + 1], id[w * 2]] {
            s.push(if (0x20..0x7F).contains(&b) { b as char } else { '?' });
        }
    }
    String::from(s.trim())
}

/// A port set up and powered, waiting for its link.
struct Prepared {
    name: String,
    port: Regs,
    st: PortState,
}

/// Command list, FIS area, power on / spin-up. The link is looked at later
/// (`finish_port`), after all ports had the debounce time together.
fn prepare_port(ctrl: usize, i: u32, port: Regs, below_4g: bool, staggered: bool) -> core::result::Result<Prepared, String> {
    let name = format!("ahci{ctrl}.p{i}");
    if !stop_port(port) {
        return Err(format!("{name}: port does not stop"));
    }
    let mem = DmaBuf::new(4096, 4096, below_4g).ok_or("no memory")?;
    let bounce = DmaBuf::new(BOUNCE, 4096, below_4g).ok_or("no memory")?;
    port.w(PX_CLB, mem.phys() as u32);
    port.w(PX_CLB + 4, (mem.phys() >> 32) as u32);
    port.w(PX_FB, (mem.phys() + 0x400) as u32);
    port.w(PX_FB + 4, ((mem.phys() + 0x400) >> 32) as u32);
    // From here on, dropping `st` stops the port and clears the addresses.
    let st = PortState { port, mem, bounce };
    port.w(PX_IE, 0);
    port.w(PX_SERR, u32::MAX);
    port.w(PX_IS, u32::MAX);
    let mut cmd = port.r(PX_CMD) | CMD_FRE | CMD_POD;
    if staggered {
        cmd |= CMD_SUD;
    }
    port.w(PX_CMD, cmd);
    Ok(Prepared { name, port, st })
}

/// Any return without a disk drops `st`, which stops the port (FRE, ST off)
/// and clears PxCLB/PxFB before the memory is freed.
fn finish_port(pp: Prepared) -> core::result::Result<Option<Disk>, String> {
    let Prepared { name, port, st } = pp;
    let det = port.r(PX_SSTS) & 0xF;
    if det != 3 {
        return Ok(None); // nothing attached (or no link)
    }
    if !wait(1000, || port.r(PX_TFD) & (TFD_BSY | TFD_DRQ) == 0) {
        return Err(format!("{name}: device stays busy (TFD {:#x})", port.r(PX_TFD)));
    }
    let sig = port.r(PX_SIG);
    if sig == SIG_ATAPI {
        kprintln!("ahci: {name}: ATAPI device (CD/DVD), not supported");
        return Ok(None);
    }
    if sig != SIG_ATA {
        kprintln!("ahci: {name}: unknown device signature {sig:#x}, skipped");
        return Ok(None);
    }
    start_port(port);
    let mut d = Disk {
        name: name.clone(),
        model: String::new(),
        port,
        lba48: false,
        block_size: 512,
        blocks: 1,
        state: Mutex::new(st),
    };
    {
        let st = d.state.lock();
        d.command(&st, ATA_IDENTIFY, 0, 0, 512, false).map_err(|e| format!("{name}: IDENTIFY: {e}"))?;
    }
    let id = d.state.lock().bounce.as_slice()[..512].to_vec();
    let w = |n: usize| u16::from_le_bytes([id[n * 2], id[n * 2 + 1]]);
    if w(49) & (1 << 9) == 0 {
        return Err(format!("{name}: no LBA support"));
    }
    d.lba48 = w(83) & (1 << 10) != 0;
    d.blocks = if d.lba48 {
        (w(100) as u64) | (w(101) as u64) << 16 | (w(102) as u64) << 32 | (w(103) as u64) << 48
    } else {
        (w(60) as u64) | (w(61) as u64) << 16
    };
    // Word 106: valid (bit 14 set, bit 15 clear) and "logical sector longer than 256 words" (bit 12).
    let w106 = w(106);
    if w106 & 0xC000 == 0x4000 && w106 & (1 << 12) != 0 {
        d.block_size = ((w(117) as usize) | (w(118) as usize) << 16) * 2;
    }
    if !(512..=4096).contains(&d.block_size) || !d.block_size.is_power_of_two() || d.blocks == 0 {
        return Err(format!("{name}: unsupported geometry ({} x {})", d.blocks, d.block_size));
    }
    d.model = ata_string(&id, 27..47);
    Ok(Some(d))
}

fn init_controller(ctrl: usize, dev: &'static pci::Device) -> core::result::Result<(), String> {
    let Bar::Memory { addr, size, .. } = dev.bars[5] else { return Err("BAR5 is not memory".into()) };
    if addr == 0 {
        return Err("BAR5 not assigned".into());
    }
    dev.set_command(0x6, 0); // memory space + bus master (status half untouched: review C3)
    let hba = Regs(map_mmio(addr, size.max(0x1100)));
    // BIOS/OS handoff (CAP2.BOH): ask for ownership, wait for the BIOS to let go.
    if hba.r(CAP2) & 1 != 0 {
        hba.w(BOHC, hba.r(BOHC) | (1 << 1));
        if !wait(25, || hba.r(BOHC) & 1 == 0) || hba.r(BOHC) & (1 << 4) != 0 {
            // BIOS busy: the spec allows it 2 s to finish.
            wait(2000, || hba.r(BOHC) & ((1 << 4) | 1) == 0);
        }
    }
    hba.w(GHC, (hba.r(GHC) | GHC_AE) & !GHC_IE);
    let cap = hba.r(CAP);
    let below_4g = cap & (1 << 31) == 0;
    let staggered = cap & (1 << 27) != 0;
    let pi = hba.r(PI);
    let vs = hba.r(VS);
    kprintln!(
        "ahci{ctrl}: {dev} version {}.{}, ports {pi:#x}, {}-bit DMA",
        vs >> 16,
        (vs >> 8) & 0xFF,
        if below_4g { 32 } else { 64 }
    );
    let mut prepared = Vec::new();
    for i in 0..32u32 {
        if pi & (1 << i) == 0 {
            continue;
        }
        let port = Regs(hba.0 + 0x100 + i as u64 * 0x80);
        match prepare_port(ctrl, i, port, below_4g, staggered) {
            Ok(pp) => prepared.push(pp),
            Err(e) => kprintln!("ahci: {e}"),
        }
    }
    // Debounce: after power-on / spin-up a link needs time to come up (DET 1
    // -> 3). All ports wait together, at most LINK_DEBOUNCE_MS.
    let t0 = time::now_ns();
    wait(LINK_DEBOUNCE_MS, || prepared.iter().all(|pp| pp.port.r(PX_SSTS) & 0xF == 3));
    let waited = (time::now_ns() - t0) / 1_000_000;
    let dets: Vec<String> = prepared.iter().map(|pp| format!("{} DET {}", pp.name, pp.port.r(PX_SSTS) & 0xF)).collect();
    kprintln!("ahci{ctrl}: links after {waited} ms: {}", dets.join(", "));
    for pp in prepared {
        match finish_port(pp) {
            Ok(Some(d)) => super::register(Arc::new(d)),
            Ok(None) => {}
            Err(e) => kprintln!("ahci: {e}"),
        }
    }
    Ok(())
}

pub fn init() {
    let ctrls = pci::devices().iter().filter(|d| d.class == 0x01 && d.subclass == 0x06 && d.prog_if == 0x01);
    for (n, d) in ctrls.enumerate() {
        if let Err(e) = init_controller(n, d) {
            kprintln!("ahci{n}: {d}: {e}");
        }
    }
}
