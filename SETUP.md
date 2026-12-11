# SETUP: VICEBOOT development toolchain on Windows 11

Host: Windows 11 Pro (build 26300), Intel i5-13400F, 128 GB RAM, VirtualBox 7.2.22.
Build environment: **WSL2, Ubuntu 24.04 LTS**, as SPEC §4 requires.
VirtualBox stays on Windows and gets called from WSL as `VBoxManage.exe`.

This file covers **Step 1 (the OS)**. Step 2 (the C64 Rust SDK, `c64-rs/`) needs nothing
installed by hand: see §7.

Every command block can be copied and pasted as it is. Where a block needs an
**Administrator** PowerShell, the heading says so.

---

## 0. Read first: WSL2 is currently broken on this machine

When I checked on 2026-11-30, both of your WSL distros (Ubuntu-20.04 and Ubuntu-24.04) failed to start:

```
Wsl/Service/CreateInstance/CreateVm/HCS/HCS_E_SERVICE_NOT_AVAILABLE
```

`HypervisorPresent` is `False`, so the Windows hypervisor (*Virtual Machine Platform*)
is not running. WSL2 needs it. **Turning it on has a side effect:** VirtualBox 7.2 then
runs on top of Hyper-V (the "NEM" backend, shown as a green turtle in the VM status bar)
instead of using VT-x directly. VMs still work, but they run slower, and timing
measurements made in VirtualBox (for example the "< 3 s to READY" boot target) get worse.
VMware Workstation 17.5+ also runs fine on Hyper-V.

This is your decision. See `QUESTIONS.md` Q1. The rest of this file assumes you choose
**option A: enable the hypervisor and use WSL2**, which I recommend. If you choose
otherwise, tell me and I'll rewrite this file.

---

## 1. Enable WSL2 (Administrator PowerShell, then reboot)

```powershell
dism.exe /online /enable-feature /featurename:VirtualMachinePlatform /all /norestart
dism.exe /online /enable-feature /featurename:Microsoft-Windows-Subsystem-Linux /all /norestart
bcdedit /set hypervisorlaunchtype auto
```

**Reboot with Start → Power → Restart** (or "Update and restart" if offered). Let the
"Working on updates" screen run to the end, and don't press the reset button, because the
feature only gets installed during that shutdown/boot pass. Check that it worked (a normal
PowerShell is enough):

```powershell
Test-Path C:\Windows\System32\vmcompute.exe   # must be True
Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending'   # must be False
```

If `vmcompute.exe` is still missing, restart once more. Then, in a normal PowerShell:

```powershell
wsl --update
wsl --set-default Ubuntu-24.04
wsl -d Ubuntu-24.04 -- uname -a
```

The last command must print a Linux kernel line (6.x, `microsoft-standard-WSL2`).
Ubuntu 20.04 is end-of-life. Don't use it for this project (you can keep it installed).

## 2. WSL resources and nested virtualization (normal PowerShell)

With nested virtualization, QEMU inside WSL2 can use KVM. Without it, the test
suite runs in pure software emulation and gets much slower.

```powershell
@'
[wsl2]
memory=32GB
processors=12
nestedVirtualization=true
'@ | Out-File -Encoding ascii "$env:USERPROFILE\.wslconfig"
wsl --shutdown
```

## 3. Ubuntu 24.04 packages (inside WSL: `wsl -d Ubuntu-24.04`)

```bash
sudo apt update && sudo apt full-upgrade -y
sudo apt install -y \
  build-essential git curl ca-certificates unzip \
  clang lld llvm \
  make autoconf automake libtool pkg-config flex bison texinfo \
  meson ninja-build cmake \
  xa65 dos2unix cc65 nasm \
  xorriso mtools gdisk parted dosfstools \
  qemu-system-x86 qemu-utils ovmf seabios \
  gdb \
  python3 python3-pip python3-venv python3-pil
sudo usermod -aG kvm "$USER"
```

What each group is for:

| Packages | Purpose | Expected version on 24.04 |
|---|---|---|
| `clang lld llvm` | Cross C/C++ compiler for VICE and picolibc, target `x86_64-unknown-none-elf`. Clang is a cross-compiler by nature, so no separate `x86_64-elf-gcc` build is needed (ADR follows in Phase 0). | clang 18 |
| `make autoconf automake libtool pkg-config flex bison texinfo` | VICE's autotools build (VICE also needs flex/bison for the monitor parser, and texinfo for the docs step) | |
| `meson ninja-build` | ninja builds libc++ (Phase 8, ADR 0017); meson for later builds | meson 1.3 |
| `cmake` | configures the libc++/libc++abi/libunwind build for user programs (ADR 0017) | |
| `xa65` | `xa` assembler, a VICE build dependency | 2.3.x |
| `dos2unix` | VICE build dependency | |
| `cc65` | **Not in the SPEC list.** `ca65`/`ld65` assemble `c64-rom-src/` and `1541-rom-src/` (their Makefiles require it), so we can verify the ROM sources against the binaries. | 2.19 |
| `nasm` | Optional for now: only if the SMP AP trampoline needs a standalone 16-bit stub (Phase 2). Small package, so it is installed already. | |
| `xorriso mtools gdisk parted dosfstools` | ISO + GPT/FAT32 image creation (`sgdisk` is in `gdisk`) | |
| `qemu-system-x86 qemu-utils ovmf seabios` | QEMU, UEFI firmware (`/usr/share/OVMF/OVMF_CODE_4M.fd`), BIOS firmware | QEMU 8.2 |
| `gdb` | Kernel debugging via QEMU's gdbstub | |
| `python3-pil` | Screenshot comparison in the test harness | |

### Enable Unix permissions on the F: drive

The sources stay on `F:\src\c64power`, which WSL sees as `/mnt/f/src/c64power`. VICE's
`configure` and `autogen.sh` need executable bits, so mount Windows drives with metadata:

```bash
sudo tee /etc/wsl.conf >/dev/null <<'EOF'
[automount]
options = "metadata,umask=022,fmask=011"

[interop]
enabled = true
appendWindowsPath = true
EOF
```

### Load KVM at every WSL start

WSL here runs without systemd, so the `kvm_intel` module isn't loaded automatically and
`/dev/kvm` doesn't exist. Without it, QEMU still works but falls back to slow software
emulation (TCG). Add a boot command (inside WSL):

```bash
sudo tee -a /etc/wsl.conf >/dev/null <<'EOF'

[boot]
command = "modprobe kvm_intel; chgrp kvm /dev/kvm; chmod 660 /dev/kvm"
EOF
```

Then in PowerShell run `wsl --shutdown` and reopen WSL. Note: build outputs (Cargo
`target/`, the VICE/picolibc build trees) go to the WSL-native filesystem
(`~/.cache/viceboot/`), because building on `/mnt/f` is several times slower. `cargo xtask`
handles this and copies the final images to `out/` on F:.

## 4. Rust (inside WSL)

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
source "$HOME/.cargo/env"
```

Don't install a toolchain by hand. In Phase 0 the repo gets a `rust-toolchain.toml`
that pins a dated **nightly** with targets `x86_64-unknown-none` and `x86_64-unknown-uefi`
and components `rust-src`, `llvm-tools`, `rustfmt`, `clippy`. The first `cargo` call in
the repo installs exactly that.

### Git line endings (both sides)

VICE's shell scripts break with CRLF. Turn off line-ending conversion **in WSL and in Windows Git**:

```bash
git config --global core.autocrlf false
git config --global core.eol lf
```
```powershell
git config --global core.autocrlf false
git config --global core.eol lf
```

> If you rely on `autocrlf=true` for other Windows projects, tell me instead. Then I'll
> set it per repository (`git config core.autocrlf false` in this repo only) plus a
> `.gitattributes`.

## 5. VirtualBox (already installed: 7.2.22 r175245)

Two **Extension Packs** are registered. The current one (7.2.22) is usable, but a stale
**7.0.10** pack under the old name is also registered and reports `VERR_VERSION_MISMATCH`.
Remove the stale one (Administrator PowerShell; the name is exact, so the
good pack "Oracle VirtualBox Extension Pack" is not touched):

```powershell
& "C:\Program Files\Oracle\VirtualBox\VBoxManage.exe" extpack uninstall "Oracle VM VirtualBox Extension Pack"
& "C:\Program Files\Oracle\VirtualBox\VBoxManage.exe" list extpacks
```

Check from WSL that interop works (`xtask test vbox` depends on it):

```bash
"/mnt/c/Program Files/Oracle/VirtualBox/VBoxManage.exe" --version
```

xHCI: since VirtualBox 7.0 the USB 2.0/3.0 controllers are part of the base package,
not the Extension Pack. I'll confirm this on your installation in the Phase 0 VirtualBox
test and record the result in `PROGRESS.md`.

## 6. Check everything

Inside WSL:

```bash
bash /mnt/f/src/c64power/tools/check-setup.sh
```

It must end with `RESULT: all required tools present`. `WARN` lines are fine, but
`/dev/kvm` should be OK. **Paste the full output back to me.** That confirmation is
the gate for continuing Phase 0.

---

## 6a. Daily use

Inside WSL:

```bash
cd /mnt/f/src/c64power
cargo xtask build        # out/viceboot.img + out/viceboot.iso
cargo xtask test all     # QEMU + VirtualBox suites, report in out/test/report.md
cargo xtask qemu --bios  # interactive (window via WSLg)
```

From Windows PowerShell:

```powershell
wsl -d Ubuntu-24.04 --cd /mnt/f/src/c64power -- cargo xtask test all
```

The first `cargo` call installs the pinned nightly from `rust-toolchain.toml`. The first build
downloads Limine and checks it against the pinned SHA-256.

## 7. Step 2: the C64 Rust SDK (`c64-rs/`, ADR 0036)

Nothing to install by hand. The first `cargo xtask test quick --area c64` (or any suite that runs
the `c64rs-*` cases) downloads and installs, into `~/.cache/viceboot/mos/` in WSL:

| Tool | Version | Note |
|---|---|---|
| rust-mos (Rust with the 6502 target `mos-unknown-none`) | 1.87.0-dev, prebuilt `rust-mos-ubuntu-24.04` release (2025-03-11) | `rust` + `rust-src` archives, SHA-256 pinned in `xtask/src/mos.rs` |
| llvm-mos SDK (clang, lld, `mos-c64-clang`) | v23.4.0 | SHA-256 as published |
| Host VICE `x64sc` | 3.10, our own build | The binary VICEBOOT runs, started on Linux for the tests |

The first build of the test programs compiles Rust's `core` for the 6502 (about 9 minutes);
later builds reuse it (`~/.cache/viceboot/c64rs-target`). No Docker: the `mrkits/rust-mos`
image is older than the prebuilt release.

Later in Step 2 (not needed yet): Exomizer, TSCrunch, ZX0 (crunchers), built from source by the
build tool with pinned versions.

## 8. Real hardware (Phase 1+, nothing to do now)

Your test PC (`docs/hardware/desktop-orion.md`): Gigabyte B760M GAMING X DDR4, BIOS F19.
To boot VICEBOOT on it later: in the BIOS, turn Secure Boot **off**. For the legacy-BIOS
test also turn **CSM** on. The i5-13400F has no iGPU, so the picture comes from the RTX
3060's GOP/VBE. Writing the USB stick (Rufus/balenaEtcher) will be documented in Phase 1.
To probe your other machines, run on each one (as Administrator, so the Secure Boot state is included):

```powershell
powershell -ExecutionPolicy Bypass -File tools\hwprobe.ps1 > docs\hardware\<machine>.md
```
