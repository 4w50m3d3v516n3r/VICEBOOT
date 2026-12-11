# ADR 0019: The settings UI: VICE's SDL menu definitions on a C64 text-screen engine

Status: accepted, 2026-12-02 (Phase 10).

## Context

SPEC §5 Phase 10 asks for a settings menu that looks and feels as if it ran on the C64 itself
(40×25 characters, the real character set from the CHARGEN ROM, VICE's palette, PETSCII frames, a
reverse-video selection bar), opened with a hotkey (default F12), with keyboard, joystick and mouse
navigation, every option a VICE resource persisted in `/config`, and "built as an internal UI
toolkit in C (or Rust via FFI) that plugs into VICE's SDL menu system, so VICE's menu definitions
stay the data source where possible".

VICEBOOT runs VICE with its headless UI (ADR 0018), not the SDL UI.

## Findings

- VICE's SDL UI is two layers: **menu definitions** (`src/arch/sdl/menu_*.c`: tables of
  `ui_menu_entry_t` with resource names, radio values, callbacks) and an **engine** (`uimenu.c`,
  `uifilereq.c`, `uimsgbox.c`, …: drawing, input, dialogs), which needs SDL.
- 47 of the menu definition files and all action handler files (`actions-*.c`, except the
  clipboard) include no SDL header. A trial compile against the headless build: 29 build as they
  are; the others need only include paths SDL's Makefile adds, plus declarations SDL's headers
  bring in indirectly (`ui_error`, `<string.h>`).
- The engine API the definitions call is small: `sdl_ui_file_selection_dialog`,
  `sdl_ui_text_input_dialog`, `sdl_ui_slider_input_dialog`, `message_box`,
  `sdl_ui_slot_selection_dialog`, a few state variables, and the drawing primitives.
- VICE runs single-threaded here (`USE_VICE_THREAD` off). The SDL UI runs its menu inside a CPU
  trap (`interrupt_maincpu_trigger_trap`), so the machine stops at an instruction boundary; snapshots
  taken from the menu are consistent.

## Decision

1. **Engine `vbui`** (C, GPL-2.0, `vice-port/vbui/`): implements the SDL engine API, drawing a
   C64 text screen instead of SDL surfaces. The UI keeps a 40×25 screen (screen codes + colour,
   like screen and colour RAM). The glyphs come from the CHARGEN ROM VICE has loaded
   (`mem_chargen_rom`, the lower-case set). The screen is drawn into VICE's palette-indexed draw
   buffer at the VIC-II's text-area position and shown through the normal render path. So the
   menu has VICE's palette and the C64 look, and it is pixel-exact on Linux and on VICEBOOT.
2. **VICE's menu definitions are compiled unchanged**: xtask copies the needed
   `src/arch/sdl/menu_*.c`, `actions-*.c` and their headers, plus `src/arch/shared/uiactions.c`,
   from the pristine tree into `src/arch/headless/vbui/`. It builds them with the engine into
   `libvbui.a`, using the headless library's compile flags and a forced shim header. The library is
   linked into x64sc (`LIBS=`; lld resolves archives in any order). `vice/` stays pristine.
3. **The top-level menu is VICEBOOT's**, in the SPEC's sections (disk drives, cartridges, user
   port, joystick, keyboard, video, audio, machine, network, snapshots, file browser, system info).
   Each section points at VICE's own submenus where they exist (`drive_menu`, `c64cart_menu`,
   `sid_c64_menu`, `snapshot_menu`, `reset_menu`, …). Sections VICE has no menu for are VICEBOOT
   menus built from the same `ui_menu_entry_t` tables: keyboard mapping, gamepad ports, display
   scaling, system info and log viewer.
4. **Input**: `/dev/vbinput` gets a UI mode (`VB_IOC_INPUT_MODE`). While the menu is open the kernel
   sends every key as a host key with its HID usage, modifiers and the character it types in the
   configured layout, plus mouse events. Gamepads keep sending joystick bits. Back in C64 mode the
   C64 matrix is cleared, so no key stays pressed in the emulation.
5. **Persistence**: when the menu closes after a change, VICE's resources are saved to
   `/config/vice/vicerc` through a temporary file and `rename` (atomic on our FAT32, ADR 0013).
   VICEBOOT's own settings (keyboard mapping, layout, menu key, pad ports) are VICE resources
   registered by the overlay, so the same file holds them, and they are applied to the kernel by
   ioctl when they change.
   *Revised after the owner's first test (2026-12-02): an invisible automatic save was not
   discoverable ("I could not find a function that saves the settings").* The main menu now has
   **Save settings** (saves at once and shows the file; says so when `/config` is in RAM because
   there is no writable boot volume, e.g. ISO boot: the kernel logs `fs.mount: /config memfs`),
   **Save settings on exit** (the automatic save, resource `VicebootAutoSave`, default on),
   **Load saved settings**, and **Default settings**. A failed save is shown on screen.
6. **System info** reads a 64 KiB kernel log history (`VB_IOC_KLOG`). The boot report lines there
   (`video.mode:`, `audio.out:`, `net.ip:`, `smp:`, …) say what was detected and which drivers run.
   The log viewer shows that log and `/logs/vice.log`.

## Testing

- **Pixel tests against Linux**: the overlay option `-vbuiscript <keys>` opens the menu after
  READY and replays menu keys. The same x64sc renders the same screen on Linux (no `/dev/vbinput`
  needed), so each top-level screen is compared frame for frame with the Linux run, as the boot
  screen is (ADR 0018).
- **End to end in QEMU**: F12 and cursor keys typed over QMP; the screenshot must equal the Linux
  reference frame scaled by the kernel. RUN/STOP closes the menu, and the C64 screen must be back.
- **Dynamic screens** (system info): the engine can dump its 40×25 text screen to the log
  (`VICEBOOT_UIDUMP`); the test checks the expected lines.

## Alternatives

- **Own menu tables only** (no VICE definitions): less code to adapt, but every VICE option would
  have to be re-entered by hand, and a VICE upgrade would not bring new options. Rejected per SPEC.
- **SDL2 with our own video/input backend**: we would get SDL's menu unchanged, but SDL's look
  (white-on-blue, ASCII font) is not the C64 look the SPEC asks for, and SDL needs a much larger
  port (ADR 0018). Rejected.
- **The menu as a separate process** (Rust, drawing straight into the kernel framebuffer): it
  cannot call VICE's resource and attach functions without an IPC layer. Rejected.
- **80-column mode**: optional in the SPEC; not built. Long file names scroll in the 40-column
  browser.

## Addendum 1 (2026-12-11): keyboard only

Owner decision: the menu does not need mouse or joystick navigation. SPEC §5 Phase 10 asks for
keyboard, joystick and mouse; the owner dropped the last two. The menu's input code
(`vbui_input.c`) handled them but was never tested; it now reads and drops mouse and gamepad
events while the menu is open, so they can't reach the C64 either. The kernel's UI input mode is
unchanged (it still reports the mouse; the input echo image and the C64 mouse emulation use the
same events).
