#!/usr/bin/env python3
"""Makes the FLI picture of c64-fx's example `aurora`: northern lights over a lake, drawn here and fitted to
FLI's rules (docs/effects/fli.md). Writes an FLI Graph 2.2 file (.bml, 17,474 bytes) and, with --preview, a PNG
of what the C64 will show.

    python3 tools/make_fli.py c64-rs/c64-fx/examples/aurora.bml [--preview aurora.png]

FLI's rules, for each line of 160 double-wide dots:
- one background colour for the whole line ($d021, changed in the border before the line);
- per 4 x 1 dots two colours of their own (the line's screen) and one that the 4 x 8 dots of the cell share
  (colour RAM);
- the left 24 dots (12 multicolour dots) show only the background: the VIC reads garbage there (the FLI bug).

The fit: the background per line and the colour RAM per cell are the colours most dots want; the two screen
colours of each 4 x 1 strip are found by trying all 136 pairs. Gradients get an ordered (Bayer) dither.
"""
import struct
import sys
import math
import random

# VICE's default palette for the x64sc (Pepto's), the colours the fit measures with.
PALETTE = [
    (0x00, 0x00, 0x00), (0xFF, 0xFF, 0xFF), (0x68, 0x37, 0x2B), (0x70, 0xA4, 0xB2),
    (0x6F, 0x3D, 0x86), (0x58, 0x8D, 0x43), (0x35, 0x28, 0x79), (0xB8, 0xC7, 0x6F),
    (0x6F, 0x4F, 0x25), (0x43, 0x39, 0x00), (0x9A, 0x67, 0x59), (0x44, 0x44, 0x44),
    (0x6C, 0x6C, 0x6C), (0x9A, 0xD2, 0x84), (0x6C, 0x5E, 0xB5), (0x95, 0x95, 0x95),
]
W, H = 160, 200
BUG = 12  # multicolour dots at the left (24 hires dots, 3 columns) that show only the background
BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]


def mix(a, b, t):
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(3))


def sky(y):
    """The sky from the top (0) to the horizon (1): night blue to a violet glow."""
    stops = [(0.0, (0, 0, 0)), (0.35, (30, 25, 90)), (0.7, (70, 50, 140)), (1.0, (110, 80, 170))]
    for (a, ca), (b, cb) in zip(stops, stops[1:]):
        if y <= b:
            return mix(ca, cb, (y - a) / (b - a))
    return stops[-1][1]


HORIZON = 128   # the lake begins
random.seed(64)
STARS = [(random.randrange(BUG, W), random.randrange(0, 80)) for _ in range(70)]


def mountains(x):
    """The height of the mountains above the horizon at x."""
    return 20 + 8 * math.sin(x / 11.0) + 6 * math.sin(x / 4.7 + 1) + 2.5 * math.sin(x / 1.9)


def aurora(x, y):
    """How bright the northern lights are at (x, y), 0 to 1, and their colour."""
    best = 0.0
    color = (0, 0, 0)
    for k, (base, amp, freq, phase, col) in enumerate([
        (52, 14, 0.045, 0.0, (90, 230, 140)),
        (70, 10, 0.06, 2.0, (120, 240, 200)),
        (38, 9, 0.035, 4.0, (150, 220, 110)),
    ]):
        curve = base + amp * math.sin(x * freq + phase) + 4 * math.sin(x * 0.17 + k)
        d = curve - y          # the curtain hangs down from its curve: bright at the curve, fading upwards
        if -3 < d < 34:
            v = (1 - abs(d) / 3) if d < 0 else math.exp(-d / 12.0)
            v *= 0.6 + 0.4 * math.sin(x * 0.5 + k * 1.7) ** 2   # vertical rays
            if v > best:
                best, color = v, col
    return best, color


def scene(x, y):
    """The picture as it should look, in RGB."""
    if y < HORIZON:
        if y > HORIZON - mountains(x):
            return (8, 6, 20) if y > HORIZON - mountains(x) + 1.5 else (90, 80, 130)
        c = sky(y / HORIZON)
        v, col = aurora(x, y)
        c = mix(c, col, min(1.0, v))
        for sx, sy in STARS:
            if (sx, sy) == (x, y) and v < 0.3:
                return (220, 220, 230)
        return c
    # The lake: the sky upside down, darker, with ripples.
    m = 2 * HORIZON - y - 1 + int(2 * math.sin(y * 0.9 + x * 0.05))
    m = max(0, min(HORIZON - 1, m))
    above = scene(x, m)
    ripple = 0.55 + 0.15 * math.sin(y * 1.7)
    return tuple(ch * ripple for ch in above)


def dist(a, b):
    return (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2


def nearest(c, allowed=range(16)):
    return min(allowed, key=lambda i: dist(c, PALETTE[i]))


def fit():
    target = [[None] * W for _ in range(H)]
    for y in range(H):
        for x in range(W):
            c = scene(x, y)
            d = (BAYER[y % 4][x % 4] / 16.0 - 0.5) * 40   # dither
            target[y][x] = tuple(max(0, min(255, ch + d)) for ch in c)
    want = [[nearest(target[y][x]) for x in range(W)] for y in range(H)]
    # The background per line: the colour most dots of it want without the dither (with it, neighbouring
    # lines would flicker between two colours in the left 24 dots, which show only the background).
    bg = []
    for y in range(H):
        counts = [0] * 16
        for x in range(W):
            counts[nearest(scene(x, y))] += 1
        bg.append(max(range(16), key=lambda i: counts[i]))
    # Colour RAM per cell of 4 x 8 dots: the colour most of its dots want, besides the background.
    cram = [[0] * 40 for _ in range(25)]
    for row in range(25):
        for col in range(40):
            counts = [0] * 16
            for y in range(row * 8, row * 8 + 8):
                for x in range(col * 4, col * 4 + 4):
                    if want[y][x] != bg[y]:
                        counts[want[y][x]] += 1
            cram[row][col] = max(range(16), key=lambda i: counts[i])
    # The screens: per 4 x 1 dots the pair (hi, lo) that fits best; the dots: which of the four each one is.
    screens = [[0] * 1000 for _ in range(8)]
    bitmap = [0] * 8000
    shown = [[0] * W for _ in range(H)]
    pairs = [(a, b) for a in range(16) for b in range(a, 16)]
    for y in range(H):
        row, n = y // 8, y % 8
        for col in range(40):
            px = [target[y][x] for x in range(col * 4, col * 4 + 4)]
            if col * 4 < BUG:
                hi = lo = 0
                choice = [0, 0, 0, 0]
            else:
                best = None
                for a, b in pairs:
                    colors = [bg[y], a, b, cram[row][col]]
                    err = sum(min(dist(p, PALETTE[c]) for c in colors) for p in px)
                    if best is None or err < best[0]:
                        best = (err, a, b)
                _, hi, lo = best
                colors = [bg[y], hi, lo, cram[row][col]]
                choice = [min(range(4), key=lambda k: dist(p, PALETTE[colors[k]])) for p in px]
            screens[n][row * 40 + col] = (hi << 4) | lo
            byte = 0
            for k in range(4):
                byte = (byte << 2) | choice[k]
                shown[y][col * 4 + k] = [bg[y], hi, lo, cram[row][col]][choice[k]]
            bitmap[row * 320 + col * 8 + n] = byte
    return bg, cram, screens, bitmap, shown


def write_bml(path, bg, cram, screens, bitmap):
    f = bytearray(17474)
    f[0:2] = struct.pack('<H', 0x3B00)
    f[2:202] = bytes(bg)
    f[0x102:0x102 + 1000] = bytes(c for r in cram for c in r)
    for n in range(8):
        f[0x502 + n * 0x400:0x502 + n * 0x400 + 1000] = bytes(screens[n])
    f[0x2502:0x2502 + 8000] = bytes(bitmap)
    open(path, 'wb').write(f)


def write_png(path, shown):
    import zlib
    raw = b''.join(b'\0' + b''.join(bytes(PALETTE[c]) * 2 for c in line) for line in shown)
    def chunk(t, d):
        return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xFFFFFFFF)
    png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', W * 2, H, 8, 2, 0, 0, 0))
    png += chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b'')
    open(path, 'wb').write(png)


def main():
    args = sys.argv[1:]
    if not args:
        sys.exit(__doc__)
    bg, cram, screens, bitmap, shown = fit()
    write_bml(args[0], bg, cram, screens, bitmap)
    if '--preview' in args:
        write_png(args[args.index('--preview') + 1], shown)


if __name__ == '__main__':
    main()
