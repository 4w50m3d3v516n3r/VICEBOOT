# Open questions for the owner

## Q1 (ANSWERED 2026-11-30: option A, hypervisor on, WSL2 works): Enable the Windows hypervisor for WSL2?

WSL2 can't start on your PC because *Virtual Machine Platform* / the hypervisor is off.
SPEC §4 says to build in WSL2.

- **A (recommended):** turn it on (SETUP.md §1). Upside: standard Linux toolchain, KVM-accelerated QEMU through nested virtualization, and the spec's intended path. Downside: VirtualBox 7.2 then runs on Hyper-V, which makes it slower, and VirtualBox timing numbers (boot time to READY) get worse. You can still switch the hypervisor off for a single measurement with `bcdedit /set hypervisorlaunchtype off` plus a reboot.
- **B:** keep the hypervisor off and build natively on Windows with MSYS2 (clang, autotools, QEMU for Windows, which has no KVM, only the slower WHPX/TCG). VirtualBox keeps full speed, but the VICE/picolibc cross build under MSYS2 is fragile and much less tested. I advise against it.
- **C:** use a separate Linux machine (or dual boot) for building, and run VirtualBox tests on Windows over the network. Most complex to automate.

## Q2 (ANSWERED 2026-11-30: yes, rename + submodules; done): May I rename the input folders to the layout in CLAUDE.md?

`vice-3.10/` → `vice/`, `c64rom/` → `c64-rom-src/`, `dos1541/` → `1541-rom-src/`, and move
`docs/Commodore 64 Schematic {1,2}.jpg` → `schematics/`. Then the paths in SPEC and CLAUDE.md are correct.
For the two nested git clones (mist64, **no license file**, Commodore-copyrighted code), I propose
**git submodules** that point to their upstream URLs. That way the repo contains links, not copies.
Also: VICE's 104 ROM `.bin` files in `vice/data/` get git-ignored, and the copies we need go to `roms/` (git-ignored as well).

## Q3 (ANSWERED 2026-11-30: yes, RTL8125/8126 are Step 1 drivers, ADR 0010): Realtek RTL8125 (2.5GbE) on your test PC

Your NIC is an RTL8125 (`10ec:8125`), not one of the RTL8139/8169/8111 the spec names. The
8125 is close to the 8169 family but needs its own init path. Should it go into the Phase 7 scope
(it's the only wired NIC on this PC)? Otherwise this PC has no network under VICEBOOT unless you use a USB NIC.

## Q4 (ANSWERED 2026-12-07: private GitHub remote, branch `main`, ADR 0033): Git remote and visibility

Q4a (ANSWERED 2026-12-07: GPL): the remote's first commit had an MIT `LICENSE` at the root, which
contradicted ADR 0004; the root `LICENSE` is now the GPL v2 text (ADR 0004 addendum 1).
The material without a clear license below stays git-ignored until you say otherwise.


Should the repo stay local, or will it go to a (private/public) remote? This affects the
licensing ADR (GPL-2.0 combined work) and how strict we have to be with ROMs and the mist64 sources.
For now these are git-ignored and exist only on your disk: the C64 schematics, *IEC Disected*,
the 1351 manual and `ui-inspiration/`. None of them has a clear redistribution license. If the repo
stays private you can tell me to commit them.

## Q5 (not blocking): VirtualBox timing under Hyper-V

With the hypervisor on (needed for WSL2, Q1), VirtualBox's emulated timers sometimes stall for up to
125 ms and then catch up (ADR 0008 addendum; QEMU: ≤ 2 ms). Long-term timing is correct. For the
later VICE/audio acceptance tests in VirtualBox this can show up as stutter that real hardware won't
have. Options when we get there (Phase 6/9):
- accept it and judge smoothness on real hardware / QEMU,
- run the VirtualBox acceptance tests with the hypervisor off (`bcdedit /set hypervisorlaunchtype off`
  + reboot; WSL2 is unavailable meanwhile, so those runs would have to be started from Windows),
- or try VirtualBox's own settings for NEM (to be researched).
No decision needed now.

## Q6 (ANSWERED 2026-12-19: leave it on, ADR 0079): Should the binary monitor be off by default?

SPEC §6 wants a "Developer mode", **off** by default, for VICE's binary monitor on the network, because
it has no password: anyone in your network can read and change the C64, and write files on the
VICEBOOT stick. Since ADR 0019 it is **on** by default, so that tools reach the machine at once.
`cargo c64 run --target` needs it.

- **Off by default** (recommended, as the SPEC says): safer in shared networks; you switch it on
  once in the menu under Network, and the setting stays.
- **On by default** (as now): `cargo c64 run --target` works on a fresh stick.

Answer: it stays on; both READMEs say so and where to switch it off (ADR 0079).

## Q7 (not blocking): May I report a compiler mistake to llvm-mos?

llvm-mos (the compiler under rust-mos) once gave the stack pointer a wrong value at the end of a function: it loads A before
it stores the sum into `$03` (docs/c64-notes.md, "The compiler can give the stack pointer a wrong value"). Our code avoids
it now, and every build looks for the pattern (ADR 0058). A report on GitHub would help others and might get it fixed, but it
is public and goes out under your account or a new one.

- **Report it** with a small program that shows it (if I can make one; so far it appeared in one of 1,883 programs).
- **Don't** (as now): the check stays.

## Q8 (ANSWERED 2026-12-28: option B, continue on the PC that has the toolchain): the build tools are not installed in this PC's WSL

On the PC where Phase 11.1 was started (`C:\src\VICEBOOT`, WSL user `hack`), Ubuntu-24.04 has
no `cargo`, no `clang`, no QEMU and no `~/.cache/viceboot`; `sudo` asks for a password, so I
cannot install them. Without them `cargo xtask` does not run at all: no kernel build, no
`test quick`, no `test qemu`. What I can run here is the host test of one crate with Windows'
cargo (`cargo test -p iecbridge`), and that is all that has been run for Phase 11.1 so far.

Either:
- **A** run SETUP.md §3 and §4 in this WSL (the `sudo apt install` block needs your password),
  then tell me; or
- **B** continue this phase on the PC that has the toolchain (SETUP.md names `F:\src\c64power`).

Until then every kernel, VICE and xtask change of this phase is written but **not built**, and
PROGRESS says so line by line.

## Q9 (for the hardware test of Phase 11.1, not blocking the code): your adapters and drives

- Which drives can you connect (1541, 1541-II, 1571, 1581)?
- The ZoomFloppy's firmware version (`cbmctrl detect` prints it, or the label). The driver
  takes version 7 and newer.
- May the hardware runs write to a disk (a scratch disk)?
- Do you have an XU1541? The SPEC says ZoomFloppy/xum1541 only. Without one, its driver is
  tested against a simulated adapter and nothing else (ADR 0031 addendum 1).
  **Answered by the hardware tries (2026-12-28/29): the owner has an XU1541 (firmware 1.18) and a
  1541, and it works (ADR 0086 addendum 1).** Still open: a ZoomFloppy, other drives.

## Q10 (ANSWERED 2026-12-28: neither as written; a middle layer, the real disk behind VICE's emulated drive, sector by sector: Phase 11.1f, ADR 0084): fast loaders from real disks, which way? (docs/protocols/iec-bridge-advanced.md)

The bridge works at KERNAL level, so games and demos with their own fast loader don't load from a
real drive. The design document compares two ways:

- **A (recommended): read the disk, then emulate it.** The ZoomFloppy's stock firmware already has
  fast transfers for disk copying; VICEBOOT reads the disk into a D64 (or G64) and VICE's emulated
  1541 runs every fast loader. Costs a wait per disk; saves go into the image (writing back only on
  request). About as much work as Phase 11.1.
- **B (the SPEC's idea): the adapter speaks each loader's protocol.** Needs our own firmware on the
  adapter and four pieces per loader; covers only the loaders done. Not recommended, except later for
  our own SDK loader on our own adapter.

Questions:
- Build A next, later, or not at all?
- Does your drive have a parallel cable (XP1541/XP1571)? It is needed for G64 copies of protected
  disks; D64 copies work with the normal cable.
