#!/usr/bin/env bash
# VICEBOOT toolchain check. Run inside WSL2 Ubuntu 24.04:
#   bash /mnt/f/src/c64power/tools/check-setup.sh
# Prints one line per tool (OK / MISSING / WARN) and exits non-zero if anything
# required is missing. Paste the full output back to the agent.
set -u
fail=0
ok()   { printf '  OK      %-22s %s\n' "$1" "$2"; }
miss() { printf '  MISSING %-22s %s\n' "$1" "$2"; fail=1; }
warn() { printf '  WARN    %-22s %s\n' "$1" "$2"; }

ver() { # name, command producing version text
    local name=$1; shift
    # Judge by the command's own exit status, not by whether it printed something:
    # e.g. `cargo --version` prints an error and exits 1 when rustup has no toolchain yet.
    local out rc
    out=$("$@" 2>&1); rc=$?
    out=$(printf '%s\n' "$out" | head -n1)
    if [ $rc -eq 0 ] && [ -n "$out" ]; then ok "$name" "$out"; else miss "$name" "exit $rc: $out"; fi
}
need() { # name, binary, version-args...
    local name=$1 bin=$2; shift 2
    if command -v "$bin" >/dev/null 2>&1; then ver "$name" "$bin" "$@"; else miss "$name" "binary '$bin' not on PATH"; fi
}

echo "== System"
ok "kernel" "$(uname -r)"
ok "distro" "$(. /etc/os-release; echo "$PRETTY_NAME")"
grep -qi microsoft /proc/version && ok "WSL" "yes" || warn "WSL" "not running under WSL"
[ -e /dev/kvm ] && [ -w /dev/kvm ] && ok "/dev/kvm" "writable (QEMU can use KVM)" \
    || warn "/dev/kvm" "missing or not writable: QEMU falls back to TCG (slow). If you just ran 'usermod -aG kvm', open a new WSL shell. See SETUP.md §2/§3"
ok "cpus / RAM" "$(nproc) / $(free -g | awk '/Mem:/{print $2}') GB"
mount | grep -q ' /mnt/f .*metadata' && ok "/mnt/f metadata" "enabled" \
    || warn "/mnt/f metadata" "not enabled: exec bits on F: unreliable. If /etc/wsl.conf already has it, run 'wsl --shutdown' in PowerShell. See SETUP.md §3"

echo "== Rust"
need "rustup" rustup --version
# cargo only works once a toolchain exists. Before rust-toolchain.toml is in the repo
# that's expected, so this is a WARN, not MISSING.
if out=$(cargo --version 2>&1); then ok "cargo" "$out"
else warn "cargo" "no toolchain yet (expected until rust-toolchain.toml exists; first cargo call in the repo installs it)"; fi

echo "== C/C++ cross toolchain + build tools"
need "clang" clang --version
need "ld.lld" ld.lld --version
need "llvm-ar" llvm-ar --version
need "llvm-objcopy" llvm-objcopy --version
need "make" make --version
need "autoconf" autoconf --version
need "automake" automake --version
need "libtool" libtoolize --version
need "pkg-config" pkg-config --version
need "flex" flex --version
need "bison" bison --version
need "meson" meson --version
need "openssl (WiC64 HTTPS test server)" openssl version
need "ninja" ninja --version
need "cmake" cmake --version
need "xa (xa65)" xa --version
need "dos2unix" dos2unix --version
need "makeinfo" makeinfo --version
need "ca65 (cc65)" ca65 --version
need "nasm" nasm --version

echo "== Image tools"
need "xorriso" xorriso -version
need "mtools (mcopy)" mcopy --version
need "sgdisk" sgdisk --version
need "parted" parted --version
need "mkfs.fat" mkfs.fat --help
need "fsck.fat" fsck.fat --help

echo "== Emulation / debug"
need "qemu-system-x86_64" qemu-system-x86_64 --version
need "qemu-img" qemu-img --version
for f in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_VARS_4M.fd; do
    [ -f "$f" ] && ok "OVMF" "$f" || miss "OVMF" "$f"
done
[ -f /usr/share/seabios/bios.bin ] && ok "SeaBIOS" "/usr/share/seabios/bios.bin" || miss "SeaBIOS" "/usr/share/seabios/bios.bin"
need "gdb" gdb --version

echo "== Python"
need "python3" python3 --version
if python3 -c 'import PIL; print(PIL.__version__)' >/dev/null 2>&1; then
    ok "Pillow" "$(python3 -c 'import PIL; print(PIL.__version__)')"
else miss "Pillow" "python3 -c 'import PIL'"; fi

echo "== VirtualBox (Windows side, via WSL interop)"
VBM="/mnt/c/Program Files/Oracle/VirtualBox/VBoxManage.exe"
if [ -x "$VBM" ]; then
    ok "VBoxManage.exe" "$("$VBM" --version 2>/dev/null | tr -d '\r')"
    "$VBM" list extpacks 2>/dev/null | tr -d '\r' | grep -q 'Usable: *false' \
        && warn "extpacks" "an unusable (stale) Extension Pack is registered. See SETUP.md §5" \
        || ok "extpacks" "all usable"
else miss "VBoxManage.exe" "$VBM"; fi

echo "== Git"
need "git" git --version
[ "$(git config --global core.autocrlf || echo unset)" = "false" ] && ok "core.autocrlf" "false" \
    || warn "core.autocrlf" "should be false (SETUP.md §4)"

echo
if [ $fail -eq 0 ]; then echo "RESULT: all required tools present"; else echo "RESULT: something is MISSING (see above)"; fi
exit $fail
