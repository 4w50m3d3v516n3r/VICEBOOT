//! The output stream (HDA spec §3.3.35–3.3.43, §4.5): the first output
//! stream descriptor (after the input descriptors), a cyclic buffer described
//! by a buffer descriptor list, 16-bit stereo PCM, one stream tag shared by
//! every DAC the plan uses.
//!
//! **Position**: from the DMA position buffer (DPLBASE) when it works, else
//! from the LPIB register. The buffer is plain memory the controller writes,
//! so reading it costs no MMIO access (in a VM: no exit to the hypervisor on
//! every 1 ms poll). It is trusted only after a check against LPIB at start,
//! and compared again every `CHECK_EVERY` reads; after `MAX_MISMATCHES`
//! disagreements the stream falls back to LPIB for good (some controllers'
//! position buffers lag or stop: Linux has `position_fix` for them).
//! `hda=lpib` on the kernel command line skips the buffer (tests).
//!
//! TODO(interrupts): no interrupt on completion (BDL IOC bits are 0); the
//! 1 kHz timer tick polls the position. With MSI, IOC on every BDL entry
//! could wake the producer instead.

use alloc::format;
use alloc::string::String;

use super::controller::{REG_TIMEOUT_MS, wait};
use super::regs::*;
use super::Controller;
use crate::boot;
use crate::dma::DmaBuf;

/// Bytes of the cyclic playback buffer, and how many BDL entries share it.
pub const RING_BYTES: usize = 32768;
const BDL_ENTRIES: usize = 8;
/// The stream tag our output uses (1..15; one stream).
const STREAM_TAG: u8 = 1;
/// How long the DMA position may take to move after RUN.
const START_TIMEOUT_MS: u64 = 100;
/// Compare the position buffer with LPIB every this many reads (~0.25 s at 1 kHz).
const CHECK_EVERY: u32 = 256;
/// Disagreements before the position buffer is given up.
const MAX_MISMATCHES: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionSource {
    /// DMA position buffer (DPLBASE).
    Buffer,
    /// The stream's LPIB register.
    Lpib,
}

/// The running output stream.
pub struct Stream {
    regs: Regs,
    sd: u64,
    /// Index of the stream descriptor (its slot in the position buffer).
    index: usize,
    pub ring: DmaBuf,
    _bdl: DmaBuf,
    posbuf: Option<DmaBuf>,
    pub source: PositionSource,
    /// Why LPIB is used, if it is.
    pub source_note: Option<String>,
    reads: u32,
    pub mismatches: u32,
    pub fifo_bytes: usize,
    pub rate: u32,
}

impl Drop for Stream {
    /// Stop the DMA engine and take the addresses away before the ring, the
    /// BDL and the position buffer are freed (a freed page goes to the next
    /// allocation, e.g. a network ring).
    fn drop(&mut self) {
        let r = self.regs;
        r.w8(self.sd + SD_CTL, r.r8(self.sd + SD_CTL) & !SD_CTL_RUN);
        wait(REG_TIMEOUT_MS, || r.r8(self.sd + SD_CTL) & SD_CTL_RUN == 0);
        if self.posbuf.is_some() {
            r.w32(DPLBASE, 0);
            r.w32(DPUBASE, 0);
        }
        r.w32(self.sd + SD_BDPL, 0);
        r.w32(self.sd + SD_BDPU, 0);
    }
}

impl Stream {
    fn lpib(&self) -> usize {
        self.regs.r32(self.sd + SD_LPIB) as usize % RING_BYTES
    }

    fn buffer_pos(&self) -> usize {
        self.posbuf.as_ref().map_or(0, |b| b.read_u32(self.index * DPIB_ENTRY) as usize % RING_BYTES)
    }

    /// Whether two positions read moments apart agree (ring distance within
    /// the FIFO plus one BDL entry).
    fn agree(&self, a: usize, b: usize) -> bool {
        let d = a.abs_diff(b);
        d.min(RING_BYTES - d) <= self.fifo_bytes + RING_BYTES / BDL_ENTRIES
    }

    fn use_lpib(&mut self, why: String) {
        self.regs.w32(DPLBASE, 0);
        self.regs.w32(DPUBASE, 0);
        self.source = PositionSource::Lpib;
        self.source_note = Some(why);
    }

    /// Byte position of the DMA engine in the ring.
    pub fn position(&mut self) -> usize {
        if self.source == PositionSource::Lpib {
            return self.lpib();
        }
        let p = self.buffer_pos();
        self.reads = self.reads.wrapping_add(1);
        if self.reads % CHECK_EVERY == 0 {
            let l = self.lpib();
            if !self.agree(p, l) {
                self.mismatches += 1;
                if self.mismatches >= MAX_MISMATCHES {
                    self.use_lpib(format!("position buffer disagreed with LPIB {} times (last {p} vs {l})", self.mismatches));
                    return l;
                }
            }
        }
        p
    }

    pub fn running(&self) -> bool {
        self.regs.r8(self.sd + SD_CTL) & SD_CTL_RUN != 0
    }
}

impl Controller {
    /// Sets up and starts the first output stream (`rate`, 16-bit stereo),
    /// switches every planned output on and applies `settings`. The ring
    /// starts silent.
    pub fn start_output(&self, rate: u32, settings: &hda::OutputSettings) -> Result<Stream, String> {
        let fmt = hda::format(rate, 2).ok_or("unsupported rate")?;
        if self.out_streams == 0 {
            return Err("controller has no output stream".into());
        }
        let below_4g = !self.addr64;
        let index = self.in_streams as usize;
        let sd = SD_BASE + SD_STRIDE * index as u64;
        let r = self.regs;
        // Stop, then stream reset: SRST set, wait for it, clear, wait.
        r.w8(sd + SD_CTL, r.r8(sd + SD_CTL) & !SD_CTL_RUN);
        wait(REG_TIMEOUT_MS, || r.r8(sd + SD_CTL) & SD_CTL_RUN == 0);
        r.w8(sd + SD_CTL, r.r8(sd + SD_CTL) | SD_CTL_SRST);
        if !wait(REG_TIMEOUT_MS, || r.r8(sd + SD_CTL) & SD_CTL_SRST != 0) {
            return Err("stream does not enter reset".into());
        }
        r.w8(sd + SD_CTL, r.r8(sd + SD_CTL) & !SD_CTL_SRST);
        if !wait(REG_TIMEOUT_MS, || r.r8(sd + SD_CTL) & SD_CTL_SRST == 0) {
            return Err("stream does not leave reset".into());
        }
        let ring = DmaBuf::new(RING_BYTES, 4096, below_4g).ok_or("no memory")?;
        let bdl = DmaBuf::new(BDL_ENTRIES * BDL_ENTRY, DMA_ALIGN, below_4g).ok_or("no memory")?;
        let chunk = RING_BYTES / BDL_ENTRIES;
        for i in 0..BDL_ENTRIES {
            bdl.write_u64(i * BDL_ENTRY, ring.phys() + (i * chunk) as u64);
            bdl.write_u32(i * BDL_ENTRY + 8, chunk as u32);
            bdl.write_u32(i * BDL_ENTRY + 12, 0); // no interrupt on completion (polled)
        }
        r.w32(sd + SD_BDPL, bdl.phys() as u32);
        r.w32(sd + SD_BDPU, (bdl.phys() >> 32) as u32);
        r.w32(sd + SD_CBL, RING_BYTES as u32);
        r.w16(sd + SD_LVI, (BDL_ENTRIES - 1) as u16);
        r.w16(sd + SD_FMT, fmt);
        r.w8(sd + SD_CTL2, (r.r8(sd + SD_CTL2) & !SD_CTL2_STRM_MASK) | STREAM_TAG << SD_CTL2_STRM_SHIFT);
        let fifo_bytes = r.r16(sd + SD_FIFOS) as usize + 1;
        // DMA position buffer (one 8-byte slot per stream descriptor).
        let (posbuf, source_note) = if boot::cmdline_has("hda=lpib") {
            (None, Some(String::from("forced by hda=lpib")))
        } else {
            match DmaBuf::new(4096, DMA_ALIGN, below_4g) {
                Some(b) => {
                    r.w32(DPUBASE, (b.phys() >> 32) as u32);
                    r.w32(DPLBASE, b.phys() as u32 | DPLBASE_ENABLE);
                    (Some(b), None)
                }
                None => (None, Some(String::from("no memory for the position buffer"))),
            }
        };
        // From here on, any error return drops `s`, which stops the stream and
        // takes the position buffer and BDL addresses away before the memory
        // is freed (Stream's Drop).
        let mut s = Stream {
            regs: r,
            sd,
            index,
            ring,
            _bdl: bdl,
            source: if posbuf.is_some() { PositionSource::Buffer } else { PositionSource::Lpib },
            posbuf,
            source_note,
            reads: 0,
            mismatches: 0,
            fifo_bytes,
            rate,
        };
        // Codec side: converter format + stream tag, paths, then the user's settings.
        for (c, p) in self.codecs.iter().zip(&self.plans) {
            for v in hda::setup_verbs(c, p, STREAM_TAG, fmt) {
                self.cmd(v)?;
            }
        }
        self.apply_output_settings(settings)?;
        // Run.
        r.w8(sd + SD_CTL, r.r8(sd + SD_CTL) | SD_CTL_RUN);
        if !wait(REG_TIMEOUT_MS, || r.r8(sd + SD_CTL) & SD_CTL_RUN != 0) {
            return Err("stream does not start".into());
        }
        // Trust the position buffer only once it follows LPIB.
        if s.source == PositionSource::Buffer {
            if !wait(START_TIMEOUT_MS, || s.lpib() != 0) {
                s.use_lpib(format!("the DMA position did not move within {START_TIMEOUT_MS} ms"));
            } else {
                // A buffer the controller never writes still reads 0.
                wait(START_TIMEOUT_MS, || s.buffer_pos() != 0);
                let (b, l) = (s.buffer_pos(), s.lpib());
                if b == 0 || !s.agree(b, l) {
                    s.use_lpib(format!("position buffer reads {b}, LPIB {l}"));
                }
            }
        }
        Ok(s)
    }

    /// Volume, mute and output choice on the codecs' amplifiers and pins.
    pub fn apply_output_settings(&self, s: &hda::OutputSettings) -> Result<(), String> {
        let only = hda::resolve_only(s.only, self.codecs.iter().zip(&self.plans));
        let s = hda::OutputSettings { only, ..*s };
        for (c, p) in self.codecs.iter().zip(&self.plans) {
            for v in hda::output_verbs(c, p, &s) {
                self.cmd(v)?;
            }
        }
        Ok(())
    }
}
