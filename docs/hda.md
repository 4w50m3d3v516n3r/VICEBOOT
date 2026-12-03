# Intel HD Audio in VICEBOOT

How sound gets from VICE's SID emulation to the speakers, how to test it in
VirtualBox and QEMU, and how to read the boot log. Decisions: ADR 0015
(driver, ring, outputs) and ADR 0023 (command fallback, position buffer,
volume/mute/output choice).

## The chain

```
VICE (ring 3)                kernel                          hardware
resid → sound.c → "viceboot" → /dev/vbaudio → audio::write → ring buffer → HDA stream DMA → codec DAC → pin
sound device                   (blocks while       (40 ms        (32 KiB, 8 BDL    (48 kHz 16-bit
(vice-port/arch/headless/ui.c)  the queue is full)  limit)        entries)          stereo)
```

- VICE runs at 48 000 Hz, so nothing is resampled. Mono is duplicated to both channels in the
  sound device.
- `bufferspace` (ioctl `VB_IOC_AUDIO_SPACE`) is the real free space: the latency limit minus what
  is queued ahead of the DMA position. VICE's speed sync uses the sound device as its clock, so
  the C64 runs at exactly the rate the sound card plays.
- Underruns play silence: every byte of the ring that isn't queued audio is zero (ADR 0015).
- Without a sound card, `/dev/vbaudio` is a null sink that drains at 48 kHz, so VICE keeps
  real time silently.

## Code

| where | what |
|---|---|
| `shared/hda/` | codec logic, host-tested: verbs, connection lists, output path planning, setup verbs, volume/mute/output verbs, stream formats, test tone |
| `kernel/src/audio/hda/regs.rs` | controller registers with their widths and bits; the MMIO accessor (the only `unsafe`) |
| `kernel/src/audio/hda/controller.rs` | PCI enable, controller reset, codec discovery, CORB/RIRB and the Immediate Command fallback |
| `kernel/src/audio/hda/codec.rs` | reads a codec's audio function group into the shared model |
| `kernel/src/audio/hda/stream.rs` | output stream: BDL, format, stream tag, position buffer or LPIB; applying output settings |
| `kernel/src/audio/mod.rs` | the ring (positions, latency limit, zero invariant), settings, boot report |
| `kernel/src/user/dev.rs` | `/dev/vbaudio` and its ioctls |
| `vice-port/arch/headless/ui.c` | VICE's `viceboot` sound device |
| `vice-port/vbui/vbui_main.c` | Audio menu, resources `VicebootAudioVolume`, `VicebootAudioMute`, `VicebootAudioOutput` |

Bring-up order: PCI command register (memory space, bus master) → BAR 0 mapped uncached →
CRST low/high → 10 ms for codecs to appear in STATESTS → CORB/RIRB (256 entries if supported) →
per codec: root node, audio function group, function group reset, D0, every widget → output
paths → stream reset, BDL, format `0x0011`, stream tag 1 → codec setup verbs (converter
format + stream, selectors, amps at 0 dB, pin out/headphone drive, EAPD) → saved volume / mute /
output → RUN.

All of it is polled with timeouts. A missing controller, codec or output path is logged, and VICE
runs silently. Nothing panics or hangs.

## Settings menu (F12 → Audio)

- **Emulator volume**: VICE's own `SoundVolume`, which scales the samples.
- **Sound card volume**: the codec amplifier, 100 % = 0 dB, then linear in dB down to −48 dB
  at 1 % (or the amplifier's whole range, if that is smaller); 0 % mutes.
  It is applied on the first amplifier after the DAC that has gain steps; every other
  amplifier on the path stays at 0 dB.
- **Mute sound card**: that amplifier's mute bit. If it has none, every other amplifier on the
  path that can mute is muted. If no amplifier can mute, the pin output is switched off.
- **Output jack** (shown only with two or more outputs): all outputs (default) or one. The
  others get their pin output switched off. A choice saved on another PC that names a pin this
  PC doesn't have plays on every output.

These are VICE resources, saved with the other settings ("Save settings", or on exit).

## Laptops with Intel's audio DSP (ADR 0024)

Many Intel laptops show their audio as PCI class 04.01 ("audio DSP", Windows: *Intel Smart Sound
Technology*). Often, as on LAPTOP-VEGA (Realtek ALC257), the codec on it is still plain HD Audio.
Windows lists it as `INTELAUDIO\FUNC_01&VEN_10EC&DEV_xxxx`. The driver takes such Intel devices
when BAR 0 holds HDA registers, and does what Linux does for them:
- D0;
- TCSEL;
- DMA snooping on;
- clock gating off during reset;
- link 0 powered with a proper clock.

The DSP itself is not used. Limits:
- Codecs on **SoundWire** (Windows: `SWD\...SoundWire` devices, no `INTELAUDIO\FUNC_01`) are not
  reached: `codecs at 0x0000`.
- Internal speakers driven by **smart amplifiers** on I2C (many gaming laptops) stay silent; the
  headphone jack works. Test with headphones too.
- Realtek per-model fixups (Linux `patch_realtek.c`) are not applied.

## Testing

### VirtualBox

VM settings → Audio: *Enable audio*, host driver as you like (Windows: *Default* or *Windows
Audio Session*), controller **Intel HD Audio**, *Enable audio output*. From the command line:

```
VBoxManage modifyvm <vm> --audio-enabled on --audio-controller hda --audio-codec stac9221 --audio-driver default --audio-out on
```

Boot `out/viceboot-debug.iso`. You should hear a three-note chime (440, 554, 659 Hz, 200 ms
each). Then VICE starts and the SID plays through the same path.

### QEMU

```
-audiodev pa,id=snd0 -device intel-hda,id=hda -device hda-output,audiodev=snd0,bus=hda.0
```

The ICH9 variant is `ich9-intel-hda`, and `hda-duplex` / `hda-micro` are other codecs. Use the
backend your host has (`pa`, `pipewire`, `alsa`, `dsound` on Windows, `coreaudio`).
`cargo xtask qemu` has no sound by default.

The automated tests (`cargo xtask test qemu`) record to WAV with
`-audiodev wav,...` and `use-timer=false`. With QEMU's default timer pacing, QEMU itself drops
chunks (ADR 0015).

| case | what |
|---|---|
| `ktest-audio-{bios,uefi}`, `-ich9-duplex-uefi` | discovery, DMA rate, tone sequence, underruns, 50 % volume and mute; the WAV is checked by xtask |
| `ktest-audio-immediate-uefi` | the same with verbs through the Immediate Command interface (`hda=immediate`) |
| `ktest-audio-ich9-duplex-lpib-bios` | the same with the position from LPIB (`hda=lpib`) |
| `vice-audio-menu-bios` | two codecs: Mute and Output jack in the menu reach the kernel |
| `ktest-vicemedia-*` | a SID tone from a C64 program in the recording |
| `ktest-audio-efi` (VirtualBox, STAC9221, null backend) | discovery, paths, DMA rate |
| `cargo test` in `shared/hda` | path planning, verbs, volume curve, mute fallbacks |

Kernel command-line switches (limine.conf `cmdline:`), for diagnosis on a real PC too:
- `hda=immediate`: send verbs through the Immediate Command interface instead of CORB/RIRB.
- `hda=lpib`: read the DMA position from LPIB instead of the position buffer.

## Reading the boot log

With `viceboot-debug` it is on screen, and always under F12 → System info → kernel log. Example
(QEMU `intel-hda` + `hda-output`):

```
audio.hda0: 00:03.0 8086:2668 class 04.03.00 (HD audio) version 1.0, streams 4 out / 4 in / 0 bidi, 64-bit DMA, codecs at 0x0001
audio.cmd: hda0 CORB/RIRB
audio.codec: hda0 address 0 vendor 1af40012, AFG 0x1, 2 widgets
audio.path: codec 0: DAC 0x02 -> Pin 0x03 (Line Out)
audio.out: hda0 48000 Hz 16-bit stereo, ring 32 KiB, FIFO 257 B, latency limit 40 ms, position from DMA position buffer
```

- `audio.hdaN`: the PCI function and vendor:device, HDA version, stream counts from GCAP, whether
  DMA can go above 4 GiB (GCAP.64OK), and STATESTS after reset (bit n = codec address n).
  `codecs at 0x0000` means no codec answered: no HDA codec on this controller (SoundWire-only laptops,
  ADR 0010).
- `audio.intel`: what was done for an Intel controller: `power state D3 -> D0`, `multi-link
  capability at 0x...` (Skylake and later), `DMA snooping switched on`, `link 0: clock select ...,
  power on`. Missing on QEMU/VirtualBox (their ICH6 controllers have no such capability).
- `audio.cmd`: `CORB/RIRB`, or `immediate command interface (<why>)` after a fallback.
- `audio.codec`: address, vendor/device ID (`10ec0897` = Realtek ALC897, `83847680` = SigmaTel
  STAC9221 in VirtualBox, `1af4xxxx` = QEMU), audio function group node, widget count.
- `audio.path`: one line per output that plays, from the converter to the jack. Every analog line
  out, speaker and headphone output plays the same stream (ADR 0015).
- `audio.skip`: outputs not used, with the reason (digital/HDMI, nothing attached, no path to a
  DAC, selector conflict).
- `audio.out`: the playing stream, or `none (<why>)`: then VICE runs silently.
  `position from LPIB (<why>)` means the position buffer was not trusted.
- `audio.settings`: a menu change of volume / mute / output was sent to the codec (with
  `(failed: ...)` if a verb got no answer).
- `audio.position: switched to LPIB (...)`: the position buffer disagreed with LPIB while playing.
- `hda: ...`: a controller or codec that failed to come up, with the reason.

## Not done yet (TODOs in the code)

- Interrupts (IOC per BDL entry + MSI); everything is polled from the 1 kHz tick.
- HDMI/DisplayPort audio (ELD, infoframes); digital pins are skipped.
- Snoop controls of AMD/ATI and NVIDIA controllers (Intel's are set, ADR 0024). Look here first if
  such a machine crackles or plays garbage.
- Smart amplifier drivers (I2C) and Realtek per-model fixups.
- Jack sense (unsolicited responses); all outputs play instead.
- Real hardware: only emulators are tested. The first real HDA machine is the desktop-orion
  (Realtek ALC897).
