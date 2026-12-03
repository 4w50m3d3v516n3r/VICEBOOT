# ADR 0015: Sound: Intel HDA, all analog outputs at once, a zero-invariant ring, polled

Status: accepted, 2026-12-01 (Phase 6)

## Decisions

1. **Codec logic in a shared crate (`shared/hda`)**, host-tested with modelled codecs (QEMU's
   `hda-output`, a Realtek-ALC897-shaped desktop codec, loops and selector conflicts). It handles
   verb encoding, connection lists (with ranges; the list length counts entries, not NIDs), output
   path planning, the setup verbs, stream formats, and the test tone. The kernel driver
   (`kernel/src/audio/hda/`, split up by ADR 0023) only talks to hardware.
2. **Every analog output plays the same stream.** All pins that can output and are configured as
   line out, speaker or headphones (configuration default not "nothing attached") get a path to an
   analog DAC, found by depth-first search through mixers and selectors (direct DAC links preferred,
   loops and depth limited, a selector is never switched against an earlier path). All those DACs
   get the same stream tag. So there is sound wherever the user plugged in, without jack detection.
   Along each path: power D0, connection selects, amplifiers unmuted at 0 dB (the caps' offset
   field), pin output enable (+ headphone drive), EAPD for external amplifiers. Digital pins
   (HDMI/S/PDIF) are skipped: HDMI audio needs ELD/infoframe handling (later, if wanted).
3. **Commands over CORB/RIRB, polled.** RIRBSTS is cleared after every response: a controller may
   stop delivering responses once RINTCNT responses arrived until the flag is cleared (QEMU does;
   found by the test). No interrupts for audio at all: a 1 kHz timer tick tracks the position.
4. **Playback: one output stream, 48 kHz 16-bit stereo, 32 KiB cyclic buffer (170 ms) in 8 BDL
   entries.** Absolute positions (`play` from LPIB extended over wraps, `write`) give:
   - **Latency limit 40 ms** (SPEC): `audio::write` takes data only up to 40 ms ahead of the DMA.
   - **Zero invariant**: every byte of the ring that isn't queued audio is zero. The buffer starts
     zeroed, and what the DMA played is zeroed right behind it. An underrun therefore plays silence,
     however far ahead the controller fetches. The first version kept only 20 ms of silence ahead
     and played 2–4 ms of stale audio when QEMU fetched in bigger bursts; the recording check found
     it.
   - **Underrun recovery**: new data restarts just past the DMA's FIFO size (+1 ms); each underrun
     episode is counted.
5. **USB Audio Class 1/2 is a Step 1 requirement (ADR 0010) but not part of this ADR**: it is open
   as Phase 6b (isochronous USB transfers first). HDMI audio and Intel's audio DSP (SST/SOF, where laptops put
   their speakers, e.g. LAPTOP-VEGA's `8086:7a50` class 04.01) are not in Phase 6 (corrected by ADR 0024: LAPTOP-VEGA's codec is HDA on the DSP's link, now driven as plain HDA). A machine without an
   HDA codec reports `audio.out: none (...)` and VICE runs silent.

## Testing

- Host (`host-hda`, 7 tests): verb and format encodings, connection lists, plans and verbs for the
  modelled codecs, termination on loops, selector conflicts, tone frequency/amplitude/DC.
- Kernel (`ktest-audio`): controller + codec + paths found, no verb timeouts; DMA rate over 2 s
  (1 % on real hardware, 5 % under emulators); a tone sequence (1000 Hz 1.5 s, 200 ms nothing,
  2000 Hz 1 s) with exactly one underrun at the gap and one at the end, none while feeding, queue
  never above 40 ms.
- **Recording (QEMU `-audiodev wav`)**, checked by xtask (`xtask/src/wav.rs`): exactly two tone
  segments, frequencies within 0.3 % (measured 999.99 / 1999.96 Hz), lengths within 25 ms
  (measured 1500.0 / 1000.0 ms), steady level, peak 16384 ± 5 %, left = right, a silent gap, and no
  clicks (the second difference of a clean sine is bounded; a dropped, repeated or stale sample
  exceeds it). A host test shows the check catches a dropped sample, a 20 ms dropout and stale data
  in the gap. Runs with ICH6 `intel-hda` + `hda-output` (BIOS, UEFI) and ICH9 + `hda-duplex` (UEFI).
- QEMU's `hda-*` codecs run with `use-timer=false`. With the default timer pacing, the emulated
  DMA sometimes ran ~4 % fast and QEMU dropped 2048-frame chunks of what the guest had played. The
  kernel saw every frame consumed and no underrun, so the loss was inside QEMU. With the backend
  pulling the data, 9 of 9 runs were exact.
- VirtualBox (`ktest-audio-efi`, HDA + STAC9221, null backend): 26 widgets, 4 analog outputs found,
  2 digital pins skipped, DMA rate within 0.2 %, underrun counts as expected. No recording there.
- Debug mode plays a three-note chime (for real PCs); `debug-console-*` run with an HDA device and
  require it. Boot tests require the `audio.out:` line.

## Alternatives

- Interrupt-driven buffer completion (IOC per BDL entry): more moving parts for no gain, since the
  1 kHz tick already gives 1 ms resolution and the ring holds 170 ms.
- Picking one output by jack detection: needs unsolicited responses and per-codec quirks; playing on
  all outputs is simpler and always audible.
- Immediate Command interface instead of CORB/RIRB: optional in the spec and missing on many
  controllers.
