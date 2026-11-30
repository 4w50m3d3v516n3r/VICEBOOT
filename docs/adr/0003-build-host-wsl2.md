# ADR 0003: Build in WSL2 (Ubuntu 24.04); VirtualBox driven from WSL via VBoxManage.exe

Status: accepted, 2026-11-30 (Phase 0). The owner chose option A in QUESTIONS.md Q1.

## Decision

- All of `cargo xtask` runs inside WSL2 Ubuntu 24.04. Sources stay on `F:\src\c64power`
  (`/mnt/f/src/c64power`, mounted with `metadata`). Build trees go to `~/.cache/viceboot`
  (WSL ext4) because `/mnt/f` is 9P and slow.
- `xtask test vbox` calls Windows' `VBoxManage.exe` through WSL interop and converts paths with `wslpath -w`.
  Test VM files and serial logs live under `out/` on F:, because VirtualBox can't read the WSL filesystem efficiently.
- Run from Windows with: `wsl -d Ubuntu-24.04 --cd /mnt/f/src/c64power -- cargo xtask <cmd>`.

## Trade-off accepted

WSL2 needs the Windows hypervisor. With it on, VirtualBox 7.2 runs on Hyper-V (NEM) instead of
using VT-x directly:
- VMs are slower. Phase 0 boots to the result line in 5.6–9.6 s (most of that is VirtualBox firmware).
- **Boot-time measurements in VirtualBox (SPEC Phase 9 target < 3 s) are pessimistic.** For that
  measurement the hypervisor can be switched off temporarily
  (`bcdedit /set hypervisorlaunchtype off` + reboot). This will be documented with the measurement.

## Alternatives

- MSYS2 native Windows build: the VICE/picolibc cross build is fragile, and QEMU has no KVM there. Rejected.
- Separate Linux build machine: too much automation overhead for one developer. Rejected.

## Known issue

`/dev/kvm` comes from the `kvm_intel` module, which WSL (no systemd here) doesn't load by itself.
SETUP.md §3 adds a `[boot] command` for it. Without it, the QEMU suite still passes but runs under TCG.
