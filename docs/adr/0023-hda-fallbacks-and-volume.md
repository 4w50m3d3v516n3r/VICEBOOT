# ADR 0023: HD Audio: Immediate Command fallback, DMA position buffer, sound card volume/mute/output

Status: accepted, 2026-12-03. Extends ADR 0015.

## Context

The owner asked for an Intel HDA driver to be written from scratch (driver brief of 2026-12-03).
One already existed and was tested (Phase 6, ADR 0015). The owner chose to keep it and close the
gaps against the brief: a module layout with named register constants, an Immediate Command
fallback, the DMA position buffer, the path log in `DAC -> ... -> Pin (type)` form, sound card
volume / mute / output choice in the settings menu, TODOs for the deferred items, and
`docs/hda.md`.

## Decisions

1. **Layout.** `kernel/src/audio/hda/{regs,controller,codec,stream}.rs`. Every register offset
   and bit is a named constant in `regs.rs` with its width, and the only `unsafe` is the MMIO
   accessor there. Codec logic stays in the host-tested `shared/hda`.
2. **PCI command register.** It is written as a dword with the upper half (the status register,
   write-1-to-clear) set to zero. Before this, the read-modify-write wrote the status bits back
   and cleared any pending error bits. That was harmless here, but wrong.
3. **Immediate Command interface as a fallback, not the default.** CORB/RIRB stays the
   transport. The driver switches to ICOI/IRII/ICS when the rings don't start or the first codec
   doesn't answer through them; the rings are stopped first, because the spec doesn't allow both
   at once. `hda=immediate` forces the fallback so that it is tested (QEMU implements it).
   ADR 0015 rejected Immediate Command as the *only* path because the interface is optional in
   the spec; that still holds.
4. **DMA position buffer, verified.** DPLBASE is enabled, and the position comes from memory
   instead of an LPIB register read. In a VM that read is an exit to the hypervisor, every 1 ms.
   The buffer is trusted only if, once the stream runs, it is non-zero and within the FIFO plus
   one BDL entry of LPIB. After that it is compared with LPIB every 256 reads, and after three
   disagreements the stream falls back to LPIB for good (logged as `audio.position:`). This is
   because some real controllers have unreliable position buffers (Linux's `position_fix`).
   `hda=lpib` forces LPIB.
5. **Sound card volume, mute, output choice** (menu: *Sound card volume*, *Mute sound card*,
   *Output jack*; VICE resources `VicebootAudioVolume`/`Mute`/`Output`, saved like every other
   setting; ioctls `VB_IOC_AUDIO_VOLUME`/`_MUTE`/`_OUTPUT`/`_OUTPUT_INFO`).
   - Volume: on the first amplifier after the DAC that has gain steps; 100 % = 0 dB (never
     boosted above, so no clipping), then linear in dB down to −48 dB at 1 %, or the amplifier's
     whole range if smaller; 0 % mutes. Other amplifiers stay at 0 dB.
   - Mute: that amplifier's mute bit. If it has none, every other amplifier on the path that has
     one. If none has one, the pin output is switched off.
   - Output choice: every output (default, ADR 0015) or one pin; the others get pin control 0.
     It is saved as codec address << 8 | pin NID. If the pin doesn't exist on this PC (a stick
     moved to another machine), every output plays, so a saved choice can never make a PC
     silent.
   - VICE's own volume stays in the menu as *Emulator volume*.
6. **Multiple codecs.** The first controller with an analog output path plays, and every analog
   codec on it gets the stream. HDMI codecs (graphics cards, digital-only codecs) have no analog
   path, so they are never chosen. This is unchanged from ADR 0015 and is now tested with two
   codecs (`vice-audio-menu-bios`).
7. **Not done, as TODOs in the code:** interrupts (IOC + MSI), HDMI audio, Intel PCH TCSEL/snoop
   quirks, jack sense (unsolicited responses).

## Alternatives

- Rewrite from scratch, as the brief asked: rejected by the owner after Step 0. The existing
  driver was tested and the gaps were small.
- Volume in software (scale samples): VICE already does that (*Emulator volume*). The brief
  asked for the codec amplifier; it also keeps full resolution at low volume.
- Linear-in-steps volume: on a codec with 74 × 1 dB steps, 50 % would be −37 dB, almost
  silent. A capped dB range (48 dB) sounds even.
- Position buffer without verification: cheaper, but a broken buffer on real hardware would
  produce stale-audio buzz with no way to notice it.

## Testing

- Host (`shared/hda`, 13 tests, 7 new): path descriptions, volume curve for three amplifier
  shapes, choosing the volume amplifier, verbs for volume/mute/output choice, mute without
  mute-capable amplifiers (another amplifier, or the pin), saved choice from another PC.
- `ktest-audio` (QEMU): new tests `command_and_position_paths` (emulators must use CORB/RIRB and
  the position buffer unless forced) and `volume_and_mute`. The recording must contain a third
  tone at 50 % that is clearly quieter (10–90 % of full level; QEMU maps gain steps linearly:
  measured peak 11052 of 16384) and no trace of the muted tone. A host test shows the WAV check
  catches an ignored mute and an ignored volume.
- New QEMU cases `ktest-audio-immediate-uefi` and `ktest-audio-ich9-duplex-lpib-bios`: the
  whole sequence through the fallbacks.
- `vice-audio-menu-bios`: two codecs, so two outputs; *Mute sound card* and *Output jack* chosen
  with keys over QMP; the kernel logs both changes.
- Not tested: real hardware (no HDA test machine available yet); the runtime position-buffer
  fallback (no emulator has a broken buffer).
