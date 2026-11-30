# ADR 0011: Input stack: HID usages everywhere, xHCI polled from the timer tick

Status: accepted, 2026-11-30 (Phase 3)

## Decisions

1. **One key code for every keyboard: USB HID usage IDs (page 0x07).** The PS/2 driver translates
   scancodes into them, USB keyboards deliver them anyway. Keymaps, menus and VICE only ever see HID
   usages.
2. **PS/2 with controller translation on (scancode set 1).** Every keyboard supports it, and the decoder
   stays small (E0 prefix, fake shifts, Pause, Print Screen). The ACPI "8042" flag is only reported:
   presence is probed, because some firmware gets the flag wrong.
3. **xHCI events are processed from the boot CPU's 1 kHz timer tick**, not via MSI/MSI-X yet. Input
   latency ≤ 1 ms is far below a C64 frame (20 ms); the code stays simple and works on every
   controller. MSI-X comes when a device needs higher throughput (mass storage, Phase 4b, or audio).
   Synchronous operations (enumeration, control transfers) poll the event ring themselves.
4. **HID: report protocol with a full report-descriptor parser**, boot protocol only as fallback for
   boot-class keyboards/mice whose descriptor can't be parsed. Covers NKRO keyboards, mice with
   wheels, tablets (absolute) and generic joysticks/gamepads (axes, hat, buttons).
5. **Xbox 360-style XInput pads** (vendor class FF/5D/01) get a dedicated decoder: they are very
   common and are not HID. Xbox One/Series (GIP protocol, needs an init handshake) is not supported
   yet; tracked in PROGRESS.md.
6. **USB 2 hubs are supported; USB 3 hubs are not configured as hubs yet.** Every USB 3 hub contains a
   USB 2 hub, so keyboards, mice and pads behind it still work through that half. USB 3 devices behind a
   USB 3 hub (fast storage) need it: Phase 4b.
7. **Keymaps in a shared crate** (`shared/c64keymap`), positional (default) and symbolic (US, German),
   verified against the KERNAL decode tables by host tests in the pipeline. See `docs/keymap.md`.

## Testing

- QEMU: PS/2 keys (incl. E0 keys, ISO key) and mouse (motion, buttons, wheel) injected over QMP;
  xHCI enumeration with keyboard, mouse, tablet, hub and a device behind the hub; USB keyboard, mouse
  and tablet reports injected over QMP and checked event by event.
- VirtualBox: PS/2 keys injected (`keyboardputscancode`); its own xHCI with USB keyboard + tablet
  enumerated and classified.
- Gamepads: QEMU can't emulate one. The gamepad path is tested with a hand-written report descriptor
  and the XInput decoder with the documented report layout. **Real-pad verification needs hardware**
  (owner's gamepad, `viceboot-debug.img` input echo).

## Alternatives

- MSI-X now: more code paths (per-controller vectors, interrupt moderation) for no benefit to input.
- Scancode set 2 without translation: not every keyboard/controller supports switching reliably.
- Boot protocol only: no gamepads, no NKRO, no wheel; rejected.
