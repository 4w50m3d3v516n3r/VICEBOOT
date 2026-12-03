//! HD Audio controller registers (Intel "High Definition Audio Specification"
//! rev. 1.0a, §3.3), with their widths, and the MMIO accessor.
//!
//! Every register is accessed with its own width: several are 8 or 16 bits
//! wide and sit next to others in the same dword (CORBCTL/CORBSTS/CORBSIZE,
//! RIRBCTL/RIRBSTS/RIRBSIZE, SDnCTL/SDnSTS), so a 32-bit access would also
//! write the neighbours (and clear their write-1-to-clear bits).

// ---------------------------------------------------------------- global (§3.3.2–3.3.33)

/// Global capabilities (16-bit).
pub const GCAP: u64 = 0x00;
/// 64-bit addressing supported.
pub const GCAP_64OK: u16 = 1 << 0;
pub const GCAP_BSS_SHIFT: u16 = 3; // bidirectional streams, 5 bits
pub const GCAP_ISS_SHIFT: u16 = 8; // input streams, 4 bits
pub const GCAP_OSS_SHIFT: u16 = 12; // output streams, 4 bits
/// Minor (8-bit) and major (8-bit) version.
pub const VMIN: u64 = 0x02;
pub const VMAJ: u64 = 0x03;
/// Global control (32-bit).
pub const GCTL: u64 = 0x08;
/// Controller reset: 0 = in reset.
pub const GCTL_CRST: u32 = 1 << 0;
/// Codec state change (16-bit, RW1C): bit n = codec n requested an address.
pub const STATESTS: u64 = 0x0E;
pub const STATESTS_MASK: u16 = 0x7FFF;
/// Interrupt control (32-bit).
pub const INTCTL: u64 = 0x20;

// ---------------------------------------------------------------- CORB / RIRB (§3.3.18–3.3.31)

/// CORB lower / upper base address (32-bit each).
pub const CORBLBASE: u64 = 0x40;
pub const CORBUBASE: u64 = 0x44;
/// CORB write pointer (16-bit).
pub const CORBWP: u64 = 0x48;
/// CORB read pointer (16-bit); bit 15 resets it.
pub const CORBRP: u64 = 0x4A;
pub const CORBRP_RST: u16 = 1 << 15;
/// CORB control (8-bit).
pub const CORBCTL: u64 = 0x4C;
/// CORB DMA engine run.
pub const CORBCTL_RUN: u8 = 1 << 1;
/// CORB size (8-bit): bits 1:0 select, bits 7:4 capability.
pub const CORBSIZE: u64 = 0x4E;
/// RIRB lower / upper base address (32-bit each).
pub const RIRBLBASE: u64 = 0x50;
pub const RIRBUBASE: u64 = 0x54;
/// RIRB write pointer (16-bit); bit 15 resets it.
pub const RIRBWP: u64 = 0x58;
pub const RIRBWP_RST: u16 = 1 << 15;
/// Responses before a response interrupt (16-bit).
pub const RINTCNT: u64 = 0x5A;
/// RIRB control (8-bit).
pub const RIRBCTL: u64 = 0x5C;
pub const RIRBCTL_RUN: u8 = 1 << 1;
/// RIRB status (8-bit, RW1C): response interrupt and overrun.
pub const RIRBSTS: u64 = 0x5D;
pub const RIRBSTS_RINTFL: u8 = 1 << 0;
pub const RIRBSTS_OIS: u8 = 1 << 2;
/// RIRB size (8-bit), as CORBSIZE.
pub const RIRBSIZE: u64 = 0x5E;

/// CORBSIZE/RIRBSIZE capability bits (7:4) and the select values (1:0).
pub const RINGSIZE_CAP_256: u8 = 1 << 6;
pub const RINGSIZE_CAP_16: u8 = 1 << 5;
pub const RINGSIZE_SEL_MASK: u8 = 0x03;
pub const RINGSIZE_SEL_256: u8 = 2;
pub const RINGSIZE_SEL_16: u8 = 1;
pub const RINGSIZE_SEL_2: u8 = 0;
/// CORB entries are 4 bytes, RIRB entries 8 (response + extended response).
pub const CORB_ENTRY: usize = 4;
pub const RIRB_ENTRY: usize = 8;
/// RIRB extended response: an unsolicited response.
pub const RIRB_EX_UNSOL: u32 = 1 << 4;

// ---------------------------------------------------------------- immediate command (§3.4.3)

/// Immediate command output (32-bit).
pub const ICOI: u64 = 0x60;
/// Immediate response input (32-bit).
pub const IRII: u64 = 0x64;
/// Immediate command status (16-bit).
pub const ICS: u64 = 0x68;
/// Immediate command busy: set to send, the controller clears it.
pub const ICS_ICB: u16 = 1 << 0;
/// Immediate result valid (RW1C).
pub const ICS_IRV: u16 = 1 << 1;

// ---------------------------------------------------------------- DMA position buffer (§3.3.32)

/// DMA position lower base address (32-bit); bit 0 enables the buffer.
pub const DPLBASE: u64 = 0x70;
pub const DPLBASE_ENABLE: u32 = 1 << 0;
/// DMA position upper base address (32-bit).
pub const DPUBASE: u64 = 0x74;
/// Bytes per stream in the position buffer (the position, then reserved).
pub const DPIB_ENTRY: usize = 8;

// ---------------------------------------------------------------- stream descriptors (§3.3.35–3.3.43)

/// First stream descriptor; input streams first, then output, then bidirectional.
pub const SD_BASE: u64 = 0x80;
pub const SD_STRIDE: u64 = 0x20;
/// Stream descriptor control: 24 bits as three bytes (bytes 0 and 2 used here).
pub const SD_CTL: u64 = 0x00;
pub const SD_CTL_SRST: u8 = 1 << 0;
pub const SD_CTL_RUN: u8 = 1 << 1;
/// Byte 2 of SD_CTL: stream number in bits 7:4 (bits 23:20 of the register).
pub const SD_CTL2: u64 = 0x02;
pub const SD_CTL2_STRM_SHIFT: u8 = 4;
pub const SD_CTL2_STRM_MASK: u8 = 0xF0;
/// Stream status (8-bit, RW1C).
pub const SD_STS: u64 = 0x03;
/// Link position in the cyclic buffer (32-bit).
pub const SD_LPIB: u64 = 0x04;
/// Cyclic buffer length (32-bit).
pub const SD_CBL: u64 = 0x08;
/// Last valid index of the BDL (16-bit).
pub const SD_LVI: u64 = 0x0C;
/// FIFO size (16-bit): bytes - 1.
pub const SD_FIFOS: u64 = 0x10;
/// Stream format (16-bit).
pub const SD_FMT: u64 = 0x12;
/// BDL lower / upper base address (32-bit each).
pub const SD_BDPL: u64 = 0x18;
pub const SD_BDPU: u64 = 0x1C;
/// A BDL entry: address (64-bit), length (32-bit), flags (32-bit; bit 0 IOC).
pub const BDL_ENTRY: usize = 16;
/// BDL and CORB/RIRB/position buffer base alignment.
pub const DMA_ALIGN: u64 = 128;

// ---------------------------------------------------------------- Intel capability list (Skylake and later)
//
// Not in the HDA 1.0a spec: Intel's audio DSP controllers (cAVS/ACE) chain
// extra capabilities from LLCH. Values from Linux include/sound/hda_register.h
// and sound/hda/controllers/intel.c (ADR 0024).

/// Offset of the first capability header (16-bit); 0 = none.
pub const LLCH: u64 = 0x14;
/// Capability header: ID in bits 27:16, next pointer in bits 15:0.
pub const CAP_HDR_ID_SHIFT: u32 = 16;
pub const CAP_HDR_ID_MASK: u32 = 0xFFF;
pub const CAP_HDR_NEXT_MASK: u32 = 0xFFFF;
/// Linux stops after this many capabilities.
pub const MAX_CAPS: usize = 10;
/// Multi-link capability ID; its links start at +0x40, 0x40 apart.
pub const ML_CAP_ID: u32 = 0x2;
pub const ML_BASE: u64 = 0x40;
/// Link capabilities (32-bit): bit n = clock n supported (0 = 6 MHz, 1 = 12,
/// 2 = 24, 3 = 48, 4 = 96, 5 = 192 MHz).
pub const ML_LCAP: u64 = 0x00;
/// Link control (32-bit): SCF (clock select, bits 3:0), SPA (set power
/// active, bit 16), CPA (current power active, bit 23).
pub const ML_LCTL: u64 = 0x04;
pub const ML_LCTL_SCF: u32 = 0xF;
pub const ML_LCTL_SPA: u32 = 1 << 16;
pub const ML_LCTL_CPA: u32 = 1 << 23;
/// Clock choice in Linux's order of preference (24, 48, 12, 96, 192 MHz).
pub const ML_SCF_PREFERRED: [u32; 5] = [2, 3, 1, 4, 5];

// ---------------------------------------------------------------- PCI config space

/// PCI command register (16-bit); the status register (RW1C) is the upper half.
pub const PCI_COMMAND: u16 = 0x04;
pub const PCI_COMMAND_MEMORY: u32 = 1 << 1;
pub const PCI_COMMAND_MASTER: u32 = 1 << 2;
/// Power management capability: PMCSR at +4, power state in bits 1:0 (0 = D0).
pub const PCI_CAP_PM: u8 = 0x01;
pub const PCI_PMCSR: u16 = 4;
pub const PCI_PMCSR_STATE: u32 = 0x3;
/// PMCSR bit 15, PME status (RW1C): written as 0.
pub const PCI_PMCSR_PME_STATUS: u32 = 1 << 15;
/// Intel: traffic class select (8-bit); Linux clears bits 2:0 (TC0).
pub const INTEL_TCSEL: u16 = 0x44;
pub const INTEL_TCSEL_MASK: u32 = 0x07;
/// Intel Skylake+: clock gating control (32-bit); MISCBDCGE is cleared while
/// the controller resets (Linux `hda_intel_init_chip`).
pub const INTEL_CGCTL: u16 = 0x48;
pub const INTEL_CGCTL_MISCBDCGE: u32 = 1 << 6;
/// Intel PCH: device control (16-bit); NOSNOOP set makes DMA skip the CPU
/// caches: our buffers are cached memory, so it must be clear.
pub const INTEL_DEVC: u16 = 0x78;
pub const INTEL_DEVC_NOSNOOP: u32 = 1 << 11;
pub const PCI_VENDOR_INTEL: u16 = 0x8086;
/// PCI classes: 04.03 = HD Audio controller, 04.01 = audio device (Intel's
/// audio DSP with an HDA link, when the firmware has the DSP enabled).
pub const PCI_CLASS_MULTIMEDIA: u8 = 0x04;
pub const PCI_SUBCLASS_AUDIO: u8 = 0x01;
pub const PCI_SUBCLASS_HDA: u8 = 0x03;

/// The controller's register window (BAR 0, mapped uncached).
#[derive(Clone, Copy)]
pub struct Regs(pub u64);

impl Regs {
    pub fn r8(&self, o: u64) -> u8 {
        // SAFETY: `o` is a register offset inside the mapped controller BAR
        // (at least 16 KiB, mapped uncached by `map_mmio`); volatile because it is MMIO.
        unsafe { ((self.0 + o) as *const u8).read_volatile() }
    }
    pub fn w8(&self, o: u64, v: u8) {
        // SAFETY: as in `r8`.
        unsafe { ((self.0 + o) as *mut u8).write_volatile(v) }
    }
    pub fn r16(&self, o: u64) -> u16 {
        // SAFETY: as in `r8`; every 16-bit register is 2-byte aligned.
        unsafe { ((self.0 + o) as *const u16).read_volatile() }
    }
    pub fn w16(&self, o: u64, v: u16) {
        // SAFETY: as in `r16`.
        unsafe { ((self.0 + o) as *mut u16).write_volatile(v) }
    }
    pub fn r32(&self, o: u64) -> u32 {
        // SAFETY: as in `r8`; every 32-bit register is 4-byte aligned.
        unsafe { ((self.0 + o) as *const u32).read_volatile() }
    }
    pub fn w32(&self, o: u64, v: u32) {
        // SAFETY: as in `r32`.
        unsafe { ((self.0 + o) as *mut u32).write_volatile(v) }
    }
}
