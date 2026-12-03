# ADR 0024: Intel audio DSP devices driven as plain HD Audio

Status: accepted, 2026-12-03. Corrects ADR 0010 and ADR 0015 on LAPTOP-VEGA.

## Context

The owner booted the HDA build on LAPTOP-VEGA (Lenovo, i7-14700HX): no sound. Windows' device list
(pasted by the owner on 2026-12-03) shows `Realtek High Definition Audio(SST)` with the ID
`INTELAUDIO\FUNC_01&VEN_10EC&DEV_0257`. That is a **Realtek ALC257 HD Audio codec**, on the HDA
link of Intel's audio DSP (`8086:7a50`, "Raptor Lake High Definition Audio Controller" in
`pci.ids`, PCI class **04.01** because the firmware has the DSP enabled).

ADR 0010, ADR 0015 and `docs/hardware/laptop-vega.md` assumed the speakers sat behind the DSP with
no HDA codec (SoundWire). That was wrong: the earlier probe listed only the NVIDIA HDMI codec,
because the hardware probe script missed the DSP device class. The codec is plain HDA. Our driver
never looked at it because it only took class 04.03.

Linux (`sound/hda/controllers/intel.c`, read 2026-12-03, see docs/resources.md) drives the same
device IDs with its legacy HDA driver (`AZX_DRIVER_SKL | AZX_DCAPS_INTEL_SKYLAKE`), whatever the
PCI class, unless DSP-only hardware (DMIC/SoundWire) makes it hand over to SOF. For analog
output through an HDA codec, the DSP isn't needed.

## Decision

- **Also take Intel class 04.01 devices**, but only if BAR 0 reads HDA version 1.0. Anything else
  is skipped with a log line.
- **Intel steps, as Linux does them:**
  - Power the function to D0 if firmware left it in D3. Linux's PCI core does this too.
  - Clear TCSEL (config 0x44, bits 2:0): every Intel controller.
  - With the multi-link capability (found by walking the capability list from LLCH 0x14, as
    `snd_hdac_bus_parse_capabilities` does; present on Skylake and later):
    - clear NOSNOOP (config 0x78 bit 11), so DMA snoops our cached buffers;
    - clear CGCTL.MISCBDCGE (config 0x48 bit 6) during the controller reset;
    - `intel_init_lctl`: if link 0 runs at the 6 MHz default (SCF 0), take it down, select
      24/48/12/96/192 MHz from LCAP in that order, and bring it up.
- **Beyond Linux, only as a last resort:** if no codec answered and link 0 is powered off, power
  it and look again. Logged.
- Everything done is logged as `audio.intel:` lines.

The DSP, its firmware and SoundWire stay unsupported (ADR 0010). Laptops whose speakers sit on
SoundWire or on I2S smart amplifiers stay silent on those speakers.

## Risks

- **Smart amplifiers:** many gaming laptops (Lenovo Legion among them) drive the internal
  speakers through separate amplifier chips on I2C (Cirrus CS35L41, AWINIC). Those need their
  own drivers. The headphone jack on the codec works without them. Whether LAPTOP-VEGA has such
  amplifiers is unknown, so **test with headphones too**.
- Realtek codecs sometimes need per-model fixups (COEF writes, pin overrides) that Linux keeps
  in `patch_realtek.c`. None are applied.
- Untested: no emulator has an Intel DSP-class HDA device or the multi-link capability. QEMU and
  VirtualBox only show that the TCSEL write and the class filter break nothing.

## Alternatives

- PCI ID list (as Linux does): needs upkeep for every new chipset. The class + register
  version check catches the same devices and rejects what isn't HDA.
- SOF/DSP driver: firmware loading, topology, IPC per generation. Far more work, and not needed
  for an HDA codec (ADR 0010 defers it).
