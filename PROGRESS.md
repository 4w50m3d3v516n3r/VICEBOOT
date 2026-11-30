# PROGRESS

Legend: `[x]` done and tested · `[~]` in progress · `[ ]` not started · `[!]` failing/blocked

**Current phase: Phase 0 (repo, toolchain, pipeline skeleton). Toolchain confirmed 2026-11-30. Next: git init + workspace + empty kernel.**

## Phase 0: Repo, toolchain, pipeline skeleton

- [x] Read `docs/SPEC.md` in full (2026-11-30)
- [x] Input check against SPEC §1 (results below)
- [x] Host hardware probe: `tools/hwprobe.ps1` → `docs/hardware/desktop-orion.md`
- [x] `SETUP.md` written for Windows 11 + WSL2 Ubuntu 24.04
- [x] `tools/check-setup.sh` toolchain checker. Run in WSL on 2026-11-30: `RESULT: all required tools present`. Bug fixed: a tool was reported OK if it printed anything, even with a non-zero exit (cargo with no toolchain showed as OK); now the exit status decides.
- [x] WSL2 works (owner chose Q1 option A: hypervisor on). It needed a second, clean restart so that VirtualMachinePlatform actually got installed.
- [x] Owner confirmed toolchain. Versions: Ubuntu 24.04.5, WSL kernel 6.18.58.1, rustup 1.29.3, clang/lld 18.1.3, meson 1.3.2, xa 2.4.0, cc65 2.19, nasm 2.16.01, xorriso 1.5.6, mtools 4.0.43, sgdisk 1.0.10, QEMU 8.2.2, OVMF 4M, gdb 15.1, Python 3.12.3, Pillow 10.2.0, VBoxManage 7.2.22r175245 (stale 7.0.10 extpack removed), KVM inside WSL working (nested, Hyper-V enlightened VMCS)
- [x] `/mnt/f` mounted with `metadata` (after `wsl --shutdown`, 2026-11-30)
- [x] Input folders renamed to the CLAUDE.md layout (Q2): `vice/`, `c64-rom-src/`, `1541-rom-src/`, `schematics/`; created `roms/`
- [x] `git init` (branch `main`), `.gitignore`, `.gitattributes`. Commits: project docs → VICE 3.10 pristine (3693 files, 0 `.bin`, verified) → mist64 repos as submodules (c64rom @5af165d, dos1541 @d7622f3). Repo readable by both Windows git and WSL git.
- Not committed (git-ignored until Q4 is settled): `schematics/`, `docs/commodore-iec-disected.pdf`, `docs/1351_manual.txt`, `ui-inspiration/` (unclear license); all ROM `.bin` files
- [ ] ADRs: 0001 Limine, 0002 clang as cross compiler, 0003 build in WSL2 (+ hypervisor trade-off), 0004 licensing (GPL-2.0 combined work)
- [ ] `docs/resources.md`: verify and record every URL from SPEC
- [ ] Cargo workspace + `rust-toolchain.toml` (pinned nightly) + `xtask`
- [ ] Empty kernel: prints to serial, exits via `isa-debug-exit`
- [ ] `xtask build` → `out/viceboot.img` + `.iso`
- [ ] `xtask test qemu`: green in QEMU BIOS + UEFI
- [ ] `xtask test vbox`: green in VirtualBox BIOS + EFI (incl. checking that xHCI works without the Extension Pack)

Phases 1–12: not started.

## Input check against SPEC §1 (2026-11-30)

| SPEC expects | Found | Status |
|---|---|---|
| `vice/` VICE ≥ 3.10 | `vice-3.10/`: **VICE 3.10** release tarball (`PACKAGE_VERSION='3.10'`), LF line endings, has `src/arch/sdl`, `src/arch/headless`, `src/userport`, `src/c64/cart` | Present, **wrong folder name** |
| `c64-rom-src/` KERNAL/BASIC (+CHARGEN?) | `c64rom/`: git clone of `github.com/mist64/c64rom` (HEAD 5af165d). BASIC 901226-01 + KERNAL 901227-03 sources (ca65). **No CHARGEN source** (CHARGEN is a glyph bitmap; it never existed as source) | Present, **wrong folder name**, no license file |
| `1541-rom-src/` | `dos1541/`: git clone of `github.com/mist64/dos1541` (HEAD d7622f3 = 1541-II 251968-03; history has 1540…1541C revisions) | Present, **wrong folder name**, no license file |
| `schematics/` | **No `schematics/` folder.** `docs/Commodore 64 Schematic 1.jpg` and `…2.jpg` (2 sheets, board revision not identified yet) | Present in a different place |
| `docs/` incl. *IEC Disected* | `docs/commodore-iec-disected.pdf` | Present |
| (not in SPEC) | `docs/1351_manual.txt` (1351 mouse, useful for c64-ui), `ui-inspiration/` (4 PNGs: logo + cartridge/Ultimate menu screenshots, for Phase 10) | Extra, will be used |
| ROM binaries | No `roms/` folder. But the VICE tarball **contains 104 ROM `.bin` files** in `vice-3.10/data/` (e.g. `C64/kernal-901227-03.bin`, `basic-901226-01.bin`, `chargen-901225-01.bin`, `DRIVES/dos1541-325302-01+901229-05.bin`) | Binaries exist, so no assembly is needed to get them. They still get checksummed against the known revisions, and the mist64 sources get assembled and compared. **These .bin files must never be committed** (`.gitignore`) |
| VICE `testprogs` (Phase 9) | Not in the release tarball (they live only in the VICE SVN repo) | **Missing**, fetch in Phase 9 at a revision matching 3.10 |
| Project root under git | Not a git repo. `c64rom/` and `dos1541/` contain their own `.git` | To do (Q2) |

Toolchain gaps found while checking: `cc65` (ca65/ld65) is needed for the ROM sources but isn't in SPEC §3, so it was added to SETUP.md.

## Host findings (2026-11-30)

- Windows 11 Pro 26300, i5-13400F (no iGPU), 128 GB, UEFI, Gigabyte B760M GAMING X DDR4 (BIOS F19). Full report: `docs/hardware/desktop-orion.md`.
- Devices that matter for the driver matrix: Intel xHCI `8086:7a60` ✓ in plan · Intel HDA `8086:7a50` + Realtek ALC897 codec `10ec:0897` ✓ in plan · AHCI `8086:7a62` ✓ · NVMe `1e4b:1202` (Maxio) ✓ · NIC **Realtek RTL8125 2.5GbE `10ec:8125`: not in the SPEC driver list** (QUESTIONS.md Q3) · GPU RTX 3060 (GOP only, as planned).
- WSL2: Ubuntu-20.04 (EOL) and Ubuntu-24.04 are installed, but **neither starts** (hypervisor off).
- VirtualBox 7.2.22 r175245 + Extension Pack 7.2.22 usable. A stale 7.0.10 Extension Pack is also registered (unusable, removal in SETUP.md §5).
- Already present: Git for Windows, Python 3.12 (Windows), Java Temurin 21, GTK3 VICE 3.8 (`F:\bin`). Missing: Rust, QEMU, Docker (Docker only for Step 2).
- Secure Boot state: unknown (the check needs admin).

## Known failures

- (resolved 2026-11-30) WSL2 did not start. History:
  - 2026-11-30 01:37 reboot: the hypervisor now runs (`HypervisorPresent=True`), but the VirtualMachinePlatform install was **not applied**. CBS.log: "Deferring startup processing at users request … requiring shutdown processing", and `RebootPending` is still set, so `vmcompute.exe` (Host Compute Service) is missing and WSL keeps failing with `HCS_E_SERVICE_NOT_AVAILABLE`. Fix: a clean Start-menu restart so servicing runs (SETUP.md §1).
