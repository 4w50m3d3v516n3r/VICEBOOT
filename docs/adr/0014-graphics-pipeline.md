# ADR 0014: Graphics: integer scaling into a RAM back buffer, native mode over "highest mode", no vsync

Status: accepted, 2026-12-01 (Phase 5)

## Decisions

1. **Layout and scaler in a shared crate (`shared/video`)**, used by the kernel (`kernel/src/gfx.rs`),
   by its host tests, and by xtask, which renders the expected screen to compare QEMU screenshots
   with, pixel for pixel.
   - **Integer scaling** by default: each C64 pixel becomes an s×s block, the picture is centred, and
     the rest of the screen is black. s = the largest that fits. If the screen is smaller than the
     picture, the middle of the picture is shown at scale 1.
   - **Pixel aspect** (option, off by default): VICE's own values (`vicii_get_pixel_aspect`:
     PAL 0.93650794 = 59/63, NTSC 0.75). Vertical scale stays an integer; the width is
     `w × s × aspect`, filled by nearest neighbour (columns 2 or 3 pixels wide at 1080p).
   - **Border modes** = VICE's (`VICIIBorderMode` normal / full / debug / none), as crops of the
     debug canvas, with the numbers from VICE's `viciisc/vicii-timing.h` (PAL: 384×272, 408×293,
     504×312, 320×200). Once VICE runs (Phase 9), VICE renders the chosen mode itself, and the
     scaler shows its whole canvas.
   - **"CRT-style filter"**: scanlines (the last output row of every C64 line at half brightness,
     only at scale ≥ 2). Off by default. Anything heavier (masks, blur, curvature) would cost CPU
     that the emulation needs, for a matter of taste. Not planned.
2. **Double buffering in RAM**: the scaler writes a full-screen `0x00RRGGBB` back buffer; per frame
   only the picture's rectangle is copied to the framebuffer (row copies into write-combined memory;
   other pixel formats are converted per pixel). A layout change clears and copies the whole screen
   once. Measured in QEMU/KVM: 1280×800 ≈ 0.2 ms, 1920×1080 ≈ 0.4 ms per frame (budget 19.95 ms).
3. **No vsync, paced by the clock.** GOP/VBE have no vertical-blank signal or page flipping, so a
   copy can tear (SPEC §2). `gfx::wait_next_frame(period)` paces frames at the C64 rate (PAL
   19.950 ms = 312 × 63 cycles at 985248 Hz): it sleeps in 1 ms timer ticks, spins for the last
   1.5 ms, never rushes to catch up (a frame more than one period late restarts the schedule and
   counts as missed). Tearing: a horizontal seam can appear wherever the copy and the monitor's
   scan-out cross; it moves because 50.125 Hz ≠ the monitor's 60 Hz. VICE's own frame skipping and
   sound-driven sync come on top in Phase 9. Measured: 50 frames within 0.01 ms of 50 × 19.950 ms,
   wake-ups ≤ 18 µs late.
4. **Native mode instead of "highest GOP mode" (deviation from SPEC Phase 5).** The mode is set
   before the kernel runs (Limine; there is no mode switch after ExitBootServices). The largest
   mode on offer is often not the best: QEMU's BIOS offers 2048×2048, and real firmware lists modes
   a laptop panel can't show (black screen) or that the monitor scales blurrily. The panel's
   native mode is the right target. So the kernel reads the **EDID** (Limine hands it over) and
   logs the native mode and whether it is in use (`video.native: ... NOT in use: set
   resolution: in limine.conf`). Limine already picks the EDID-preferred mode where it can
   (observed: QEMU UEFI 1280×800 = EDID native). The fix where it doesn't is `resolution: WxH`
   in `limine.conf`, which VICEBOOT can now write itself (Phase 4 made the boot partition
   writable); the settings UI gets that option in Phase 10. Mode list (Limine framebuffer
   revision 1) and EDID are in the boot report.
5. Two `limine` crate 0.6.5 quirks: the framebuffer request is made at revision 1 with
   `new_raw` (the crate's `new()` asks for revision 0, without the mode list), and the EDID is read
   by the `limine.h` offsets, because the crate's `edid()` builds a slice from a pointer that may be
   null.

## Testing

- Host (`host-video`): VICE canvas sizes per border mode; layouts for 1280×800, 1920×1080,
  1024×768, 800×600, 640×480, 2560×1440, 3840×2160 (hand-computed expectations); every output
  pixel traced back to its source pixel; aspect widths (2 or 3) without skipped columns;
  scanlines; small screens.
- Kernel (`ktest-video`, QEMU BIOS + UEFI, VirtualBox EFI): 4 border modes × aspect × scanlines,
  each read back from the framebuffer (every 3rd pixel plus whole edge rows/columns) and compared
  exactly; 100-frame timing must stay under a quarter frame; 50 paced frames within 2 ms (30 ms on
  VirtualBox, ADR 0008); EDID parser on a known block, bad checksum refused.
- Screenshot: the final picture stays up and xtask compares the QEMU screenshot with the expected
  screen in **every pixel**, at 1280×800 (BIOS, UEFI), 1920×1080 (BIOS, UEFI), 800×600, 640×480
  (scales 2, 3, 2, 1). A host test proves the comparison catches a single wrong pixel.

- `cmdline: video-test` (`out/viceboot-video.img`, for real screens): the test picture at
  50.125 Hz with key controls (border mode, aspect, scanlines, PAL/NTSC, moving bar) and a status
  line. QEMU `video-test-{bios,uefi}` types `2` and `S` through QMP and compares the screenshot with
  the expected screen for full borders + scanlines (everything below the status line, exactly).

## Alternatives

- Bilinear / fractional scaling to fill the screen: blurry C64 pixels and more CPU. Rejected as the
  default; the aspect option is the only non-integer step.
- Scaling straight into the framebuffer without a back buffer: saves one copy, but menus and
  overlays (Phase 10) need a RAM buffer to compose in, and reading WC memory is very slow.
- `bochs-display` / `virtio-gpu` drivers for VMs: not needed (GOP works there too). Possible later.
