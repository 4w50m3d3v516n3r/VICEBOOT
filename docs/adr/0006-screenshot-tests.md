# ADR 0006: Screenshot tests against a computed pattern, not stored golden PNGs

Status: accepted, 2026-11-30 (Phase 1)

## Decision

- The "golden image" for framebuffer tests is a **function**, `testpattern::color_at(x, y, w, h)`
  in `shared/testpattern`. It's used by the kernel (draws the pattern) and by xtask (checks it).
- A screenshot passes if its size equals the framebuffer size the kernel reported on serial
  (`boot.fb0: WxH ...`) **and** every probe point from `testpattern::sample_points` is within ±8 per
  channel of the expected colour. Probe points stay ≥3 px from colour edges, so rounding can't flip
  a result.
- Screenshots: QEMU via QMP `screendump` (PNG), VirtualBox via `controlvm screenshotpng`.
- A passing normal boot **holds** (doesn't exit QEMU), so the picture is still on screen when the
  harness captures it. The harness then sends QMP `quit` (QEMU exit status 0).
- Self-check: `harness-rejects-wrong-screenshot` feeds an all-black image of the right size into
  the checker and requires a rejection.

## Why

- Limine picks the video mode, and it differs per firmware and VM (QEMU 1280×800, VirtualBox
  1024×768; real PCs: anything). Stored PNGs would need one golden file per resolution.
- The pattern catches the typical framebuffer bugs: wrong channel order or masks (coloured bars),
  wrong pitch (skewed checkerboard), wrong width/height (frame + size check).

## Alternatives

- Stored golden PNGs with a fuzzy diff: fragile across resolutions, and they'd have to be refreshed
  by hand whenever anything changes. That approach stays for the C64 screen (Phase 9), where the
  emulator output has a fixed size.
- Python + Pillow (SPEC §3): works, but it's a second language in the harness for something that
  is 60 lines of Rust with the `png` crate. Pillow stays installed for ad-hoc analysis.
