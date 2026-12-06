//! NVMe driver (Phase 4b), NVMe base spec 1.4 (the parts every controller has).
//!
//! - PCI class 01/08/02, BAR0. The controller is reset (CC.EN = 0) and set up
//!   from scratch: admin queue, one I/O queue pair, polled (no interrupts).
//! - Every active namespace with a 512 B–4 KiB block format and no metadata
//!   becomes a block device `nvme<N>.n<nsid>`.
//! - Transfers go through a 64 KiB DMA bounce buffer with a fixed PRP list
//!   (limited further by the controller's MDTS).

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

const PAGE: usize = 4096;
const BOUNCE: usize = 64 * 1024;
const QSIZE: u16 = 64;
const IO_TIMEOUT_MS: u64 = 10_000;

const REG_CAP: u64 = 0x00;
const REG_VS: u64 = 0x08;
const REG_CC: u64 = 0x14;
const REG_CSTS: u64 = 0x1C;
const REG_AQA: u64 = 0x24;
const REG_ASQ: u64 = 0x28;
const REG_ACQ: u64 = 0x30;

const OPC_FLUSH: u8 = 0x00;
const OPC_WRITE: u8 = 0x01;
const OPC_READ: u8 = 0x02;
const ADM_CREATE_SQ: u8 = 0x01;
const ADM_CREATE_CQ: u8 = 0x05;
const ADM_IDENTIFY: u8 = 0x06;

#[derive(Clone, Copy)]
struct Regs(u64);

impl Regs {
    fn r32(&self, off: u64) -> u32 {
        // SAFETY: inside the mapped BAR0.
        unsafe { ((self.0 + off) as *const u32).read_volatile() }
    }
    fn w32(&self, off: u64, v: u32) {
        // SAFETY: as above.
        unsafe { ((self.0 + off) as *mut u32).write_volatile(v) }
    }
    fn r64(&self, off: u64) -> u64 {
        self.r32(off) as u64 | (self.r32(off + 4) as u64) << 32
    }
    fn w64(&self, off: u64, v: u64) {
        self.w32(off, v as u32);
        self.w32(off + 4, (v >> 32) as u32);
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

/// A submission/completion queue pair, one command at a time.
struct Queue {
    qid: u16,
    sq: DmaBuf,
    cq: DmaBuf,
    tail: u16,
    head: u16,
    phase: bool,
    cid: u16,
}

impl Queue {
    fn new(qid: u16) -> Option<Queue> {
        Some(Queue {
            qid,
            sq: DmaBuf::new(QSIZE as usize * 64, PAGE as u64, false)?,
            cq: DmaBuf::new(QSIZE as usize * 16, PAGE as u64, false)?,
            tail: 0,
            head: 0,
            phase: true,
            cid: 0,
        })
    }
}

struct Ctrl {
    regs: Regs,
    stride: u64,
    name: String,
}

impl Ctrl {
    /// Submits `cmd` (16 dwords; the command ID is filled in) and polls for its
    /// completion. Returns completion dword 0.
    fn submit(&self, q: &mut Queue, mut cmd: [u32; 16]) -> core::result::Result<u32, BlockError> {
        q.cid = q.cid.wrapping_add(1);
        cmd[0] = (cmd[0] & 0xFFFF) | (q.cid as u32) << 16;
        let slot = q.tail as usize * 64;
        for (i, d) in cmd.iter().enumerate() {
            q.sq.write_u32(slot + i * 4, *d);
        }
        q.tail = (q.tail + 1) % QSIZE;
        self.regs.w32(0x1000 + (2 * q.qid as u64) * self.stride, q.tail as u32);
        let at = q.head as usize * 16;
        let ok = wait(IO_TIMEOUT_MS, || (q.cq.read_u32(at + 12) >> 16) & 1 == q.phase as u32);
        if !ok {
            kprintln!("nvme: {}: queue {} command {:#x} timed out (CSTS {:#x})", self.name, q.qid, cmd[0] & 0xFF, self.regs.r32(REG_CSTS));
            return Err(BlockError::Timeout);
        }
        let dw0 = q.cq.read_u32(at);
        let dw3 = q.cq.read_u32(at + 12);
        q.head = (q.head + 1) % QSIZE;
        if q.head == 0 {
            q.phase = !q.phase;
        }
        self.regs.w32(0x1000 + (2 * q.qid as u64 + 1) * self.stride, q.head as u32);
        let status = (dw3 >> 17) & 0x7FFF;
        if dw3 & 0xFFFF != q.cid as u32 || status != 0 {
            kprintln!(
                "nvme: {}: command {:#x} failed: status type {} code {:#x} (cid {} want {})",
                self.name,
                cmd[0] & 0xFF,
                (status >> 8) & 7,
                status & 0xFF,
                dw3 & 0xFFFF,
                q.cid
            );
            return Err(BlockError::Device);
        }
        Ok(dw0)
    }
}

struct IoState {
    q: Queue,
    bounce: DmaBuf,
    /// PRP list for pages 1.. of the bounce buffer.
    prp_list: DmaBuf,
}

struct Shared {
    ctrl: Ctrl,
    io: Mutex<IoState>,
    max_bytes: usize,
}

pub struct Namespace {
    name: String,
    model: String,
    nsid: u32,
    block_size: usize,
    blocks: u64,
    shared: Arc<Shared>,
}

fn prps(st: &IoState, bytes: usize) -> (u64, u64) {
    let p1 = st.bounce.phys();
    let p2 = match bytes.div_ceil(PAGE) {
        0 | 1 => 0,
        2 => p1 + PAGE as u64,
        _ => st.prp_list.phys(),
    };
    (p1, p2)
}

impl Namespace {
    fn rw(&self, lba: u64, read: Option<&mut [u8]>, write: Option<&[u8]>) -> Result<()> {
        let len = read.as_ref().map(|b| b.len()).or(write.map(|b| b.len())).unwrap_or(0);
        check(self, lba, len)?;
        let mut st = self.shared.io.lock();
        let max = (self.shared.max_bytes / self.block_size).min(65536);
        let mut done = 0usize;
        let mut rbuf = read;
        while done < len {
            let n = ((len - done) / self.block_size).min(max);
            let bytes = n * self.block_size;
            let at = lba + (done / self.block_size) as u64;
            let (p1, p2) = prps(&st, bytes);
            let opc = if write.is_some() { OPC_WRITE } else { OPC_READ };
            if let Some(w) = write {
                // SAFETY: bytes <= BOUNCE.
                unsafe { core::ptr::copy_nonoverlapping(w[done..].as_ptr(), st.bounce.virt(), bytes) };
            }
            let mut c = [0u32; 16];
            c[0] = opc as u32;
            c[1] = self.nsid;
            c[6] = p1 as u32;
            c[7] = (p1 >> 32) as u32;
            c[8] = p2 as u32;
            c[9] = (p2 >> 32) as u32;
            c[10] = at as u32;
            c[11] = (at >> 32) as u32;
            c[12] = (n - 1) as u32;
            let IoState { q, .. } = &mut *st;
            self.shared.ctrl.submit(q, c)?;
            if let Some(r) = rbuf.as_deref_mut() {
                r[done..done + bytes].copy_from_slice(&st.bounce.as_slice()[..bytes]);
            }
            done += bytes;
        }
        Ok(())
    }
}

impl BlockDevice for Namespace {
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
        let mut st = self.shared.io.lock();
        let mut c = [0u32; 16];
        c[0] = OPC_FLUSH as u32;
        c[1] = self.nsid;
        self.shared.ctrl.submit(&mut st.q, c).map(|_| ())
    }
}

fn identify(ctrl: &Ctrl, admin: &mut Queue, buf: &DmaBuf, cns: u32, nsid: u32) -> core::result::Result<(), String> {
    let mut c = [0u32; 16];
    c[0] = ADM_IDENTIFY as u32;
    c[1] = nsid;
    c[6] = buf.phys() as u32;
    c[7] = (buf.phys() >> 32) as u32;
    c[10] = cns;
    ctrl.submit(admin, c).map(|_| ()).map_err(|e| format!("IDENTIFY cns {cns} nsid {nsid}: {e}"))
}

fn text(b: &[u8]) -> String {
    String::from(core::str::from_utf8(b).unwrap_or("?").trim_matches(|c: char| c == ' ' || c == '\0'))
}

fn init_controller(n: usize, dev: &'static pci::Device) -> core::result::Result<(), String> {
    let name = format!("nvme{n}");
    let Bar::Memory { addr, size, .. } = dev.bars[0] else { return Err("BAR0 is not memory".into()) };
    if addr == 0 {
        return Err("BAR0 not assigned".into());
    }
    dev.set_command(0x6, 0); // memory space + bus master (status half untouched: review C3)
    let regs = Regs(map_mmio(addr, size.max(0x2000)));
    let cap = regs.r64(REG_CAP);
    let mqes = (cap & 0xFFFF) as u16 + 1;
    let stride = 4u64 << ((cap >> 32) & 0xF);
    let timeout_ms = ((cap >> 24) & 0xFF).max(1) * 500;
    let mps_min = (cap >> 48) & 0xF;
    if mps_min != 0 {
        return Err(format!("minimum page size {} KiB (only 4 KiB is supported)", 4 << mps_min));
    }
    if cap & (1 << 37) == 0 {
        return Err("no NVM command set".into());
    }
    let vs = regs.r32(REG_VS);
    // Reset: disable and wait until not ready.
    regs.w32(REG_CC, regs.r32(REG_CC) & !1);
    if !wait(timeout_ms, || regs.r32(REG_CSTS) & 1 == 0) {
        return Err("controller does not disable".into());
    }
    let qsize = QSIZE.min(mqes);
    if qsize < QSIZE {
        return Err(format!("queues limited to {mqes} entries"));
    }
    let mut admin = Queue::new(0).ok_or("no memory")?;
    regs.w32(REG_AQA, ((QSIZE as u32 - 1) << 16) | (QSIZE as u32 - 1));
    regs.w64(REG_ASQ, admin.sq.phys());
    regs.w64(REG_ACQ, admin.cq.phys());
    // NVM command set, 4 KiB pages, round robin, SQ entry 64 B (2^6), CQ entry 16 B (2^4).
    regs.w32(REG_CC, (6 << 16) | (4 << 20) | 1);
    if !wait(timeout_ms, || regs.r32(REG_CSTS) & 3 != 0) || regs.r32(REG_CSTS) & 2 != 0 {
        let csts = regs.r32(REG_CSTS);
        regs.w32(REG_CC, regs.r32(REG_CC) & !1);
        wait(timeout_ms, || regs.r32(REG_CSTS) & 1 == 0);
        return Err(format!("controller does not become ready (CSTS {csts:#x})"));
    }
    // Any failure from here on: disable the controller again before the
    // queues and buffers are freed (it would keep the queue addresses).
    let off = |e: String| {
        regs.w32(REG_CC, regs.r32(REG_CC) & !1);
        wait(timeout_ms, || regs.r32(REG_CSTS) & 1 == 0);
        e
    };
    let ctrl = Ctrl { regs, stride, name: name.clone() };
    let buf = DmaBuf::new(PAGE, PAGE as u64, false).ok_or("no memory").map_err(|e| off(e.into()))?;
    identify(&ctrl, &mut admin, &buf, 1, 0).map_err(off)?;
    let id = buf.as_slice().to_vec();
    let model = text(&id[24..64]);
    let mdts = id[77];
    let nn = u32::from_le_bytes(id[516..520].try_into().unwrap());
    let max_bytes = if mdts == 0 { BOUNCE } else { BOUNCE.min(PAGE << mdts) };

    // I/O queue pair 1.
    let q = Queue::new(1).ok_or("no memory").map_err(|e| off(e.into()))?;
    let mut c = [0u32; 16];
    c[0] = ADM_CREATE_CQ as u32;
    c[6] = q.cq.phys() as u32;
    c[7] = (q.cq.phys() >> 32) as u32;
    c[10] = ((QSIZE as u32 - 1) << 16) | 1;
    c[11] = 1; // physically contiguous, no interrupts
    ctrl.submit(&mut admin, c).map_err(|e| off(format!("create I/O CQ: {e}")))?;
    let mut c = [0u32; 16];
    c[0] = ADM_CREATE_SQ as u32;
    c[6] = q.sq.phys() as u32;
    c[7] = (q.sq.phys() >> 32) as u32;
    c[10] = ((QSIZE as u32 - 1) << 16) | 1;
    c[11] = (1 << 16) | 1; // CQ 1, physically contiguous
    ctrl.submit(&mut admin, c).map_err(|e| off(format!("create I/O SQ: {e}")))?;

    let bounce = DmaBuf::new(BOUNCE, PAGE as u64, false).ok_or("no memory").map_err(|e| off(e.into()))?;
    let prp_list = DmaBuf::new(PAGE, PAGE as u64, false).ok_or("no memory").map_err(|e| off(e.into()))?;
    for i in 1..BOUNCE / PAGE {
        prp_list.write_u64((i - 1) * 8, bounce.phys() + (i * PAGE) as u64);
    }

    // Active namespaces (CNS 2: list of up to 1024 NSIDs).
    identify(&ctrl, &mut admin, &buf, 2, 0).map_err(off)?;
    let nsids: Vec<u32> = buf.as_slice()[..PAGE].chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).take_while(|&n| n != 0).collect();
    let mut found = Vec::new();
    for nsid in nsids {
        identify(&ctrl, &mut admin, &buf, 0, nsid).map_err(off)?;
        let d = buf.as_slice();
        let nsze = u64::from_le_bytes(d[0..8].try_into().unwrap());
        let flbas = (d[26] & 0xF) as usize;
        let lbaf = u32::from_le_bytes(d[128 + flbas * 4..132 + flbas * 4].try_into().unwrap());
        let (lbads, ms) = ((lbaf >> 16) & 0xFF, lbaf & 0xFFFF);
        if nsze == 0 || !(9..=12).contains(&lbads) || ms != 0 {
            kprintln!("nvme: {name}.n{nsid}: unsupported format (size {nsze}, 2^{lbads} B blocks, {ms} B metadata), skipped");
            continue;
        }
        found.push((nsid, nsze, 1usize << lbads));
    }
    kprintln!(
        "{name}: {dev} version {}.{}, \"{model}\", {nn} namespace(s), max transfer {} KiB",
        vs >> 16,
        (vs >> 8) & 0xFF,
        max_bytes / 1024
    );
    let shared = Arc::new(Shared { ctrl, io: Mutex::new(IoState { q, bounce, prp_list }), max_bytes });
    // The admin queue stays allocated for the controller's lifetime.
    core::mem::forget(admin);
    for (nsid, blocks, block_size) in found {
        super::register(Arc::new(Namespace {
            name: format!("{name}.n{nsid}"),
            model: model.clone(),
            nsid,
            block_size,
            blocks,
            shared: shared.clone(),
        }));
    }
    Ok(())
}

pub fn init() {
    let ctrls = pci::devices().iter().filter(|d| d.class == 0x01 && d.subclass == 0x08 && d.prog_if == 0x02);
    for (n, d) in ctrls.enumerate() {
        if let Err(e) = init_controller(n, d) {
            kprintln!("nvme{n}: {d}: {e}");
        }
    }
}
