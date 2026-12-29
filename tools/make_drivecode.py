#!/usr/bin/env python3
"""Assembles the code that runs in a real 1541 (shared/iecbridge/drivecode/*.a65) and writes its
bytes to shared/iecbridge/src/drivecode.rs.

In WSL, from the repository:
    python3 tools/make_drivecode.py

Needs `xa` (Ubuntu: package xa65), the assembler OpenCBM uses for these files.
"""
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "shared/iecbridge/drivecode"
PROGRAMS = [
    ("S2", "s2.a65", 0x0700, "The `s2` transfer: bytes in pairs of bits, each pair confirmed (ATN from the PC, CLK from the drive)."),
    ("TURBO_READ", "turboread1541.a65", 0x0500, "Reads blocks on request and sends them with [`S2`]; track 0 ends it."),
]

out = [
    "//! The bytes of the programs in `../drivecode/` (OpenCBM, 3-clause BSD licence; see the README",
    "//! there). Made by `tools/make_drivecode.py`: do not edit.",
    "",
]
for name, file, address, what in PROGRAMS:
    with tempfile.TemporaryDirectory() as d:
        binary = pathlib.Path(d) / "out.bin"
        subprocess.run(["xa", "-o", str(binary), str(SRC / file)], check=True)
        code = binary.read_bytes()
    assert 0 < len(code) <= 256, f"{file}: {len(code)} bytes do not fit one buffer of the drive"
    out.append(f"/// {what} From `{file}`.")
    out.append(f"pub const {name}_AT: u16 = 0x{address:04X};")
    out.append(f"pub const {name}: [u8; {len(code)}] = [")
    for i in range(0, len(code), 16):
        out.append("    " + " ".join(f"0x{b:02X}," for b in code[i:i + 16]))
    out.append("];")
    out.append("")
    print(f"{file}: {len(code)} bytes at ${address:04X}")
(ROOT / "shared/iecbridge/src/drivecode.rs").write_text("\n".join(out).rstrip("\n") + "\n", newline="\n")
