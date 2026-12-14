#!/usr/bin/env python3
"""Makes a .sid file (PSID version 2) from 6502 assembly: the tunes of c64-sound's example and tests.

In WSL, from the repository:
    python3 tools/make_sid.py c64-rs/tests/tunes/test.s c64-rs/tests/tunes/test.sid --songs 4 --timers 2

The source begins with `jmp init` and `jmp play`. The llvm-mos tools are those that `cargo xtask` has installed.
"""
import argparse
import pathlib
import struct
import subprocess
import tempfile

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument("source")
p.add_argument("output")
p.add_argument("--address", type=lambda s: int(s, 16), default=0xA000, help="hexadecimal (default: A000)")
p.add_argument("--title", default="Test")
p.add_argument("--author", default="VICEBOOT")
p.add_argument("--released", default="2026 c64-rs")
p.add_argument("--songs", type=int, default=1)
p.add_argument("--first", type=int, default=1)
p.add_argument("--timers", type=int, default=0, help="bit 0: song 1 sets CIA 1's timer A")
p.add_argument("--clock", type=int, default=1, help="1 PAL, 2 NTSC, 3 both")
a = p.parse_args()

tools = next(pathlib.Path.home().glob(".cache/viceboot/mos/**/bin/mos-c64-clang")).parent
with tempfile.TemporaryDirectory() as d:
    subprocess.run([tools / "mos-c64-clang", "-c", a.source, "-o", f"{d}/t.o"], check=True)
    subprocess.run([tools / "ld.lld", "--image-base=0", "--oformat", "binary", f"-Ttext=0x{a.address:x}", "-e", "0", f"{d}/t.o", "-o", f"{d}/t.bin"], check=True)
    code = pathlib.Path(f"{d}/t.bin").read_bytes()

text = [s.encode("cp1252")[:31] for s in (a.title, a.author, a.released)]
head = struct.pack(">4s7HI32s32s32sH4x", b"PSID", 2, 0x7C, 0, a.address, a.address + 3, a.songs, a.first, a.timers, *text, a.clock << 2)
assert len(head) == 0x7C
pathlib.Path(a.output).write_bytes(head + struct.pack("<H", a.address) + code)
print(f"{a.output}: {len(code)} bytes for ${a.address:04X} to ${a.address + len(code) - 1:04X}")
