# External resources

Every external resource, with where it lives, its license and what we use from it.
"Checked" = HTTP check with curl on 2026-11-30 (status after redirects). A 403 from SourceForge
means bot blocking, not "gone". Those pages get checked by hand when they're needed.

## In use (Phase 0)

| Resource | URL (verified) | License | Used for |
|---|---|---|---|
| Limine 12.11.3 binary release | https://github.com/Limine-Bootloader/Limine/releases/tag/v12.11.3 (`limine-binary.tar.xz`, SHA-256 `db529e27919dfac716e59992fedc7930271debc86eb584461ebea59c6ad07b7b`, GPG-verified, key `05D29860D0A0668AAEFB9D691F3C021BECA23821`) | BSD-2-Clause (+ notices in `3RDPARTY.md`, shipped on the image) | Bootloader (ADR 0001) |
| Limine docs `CONFIG.md`, `USAGE.md` at v12.11.3 | https://github.com/limine-bootloader/limine/blob/v12.11.3/CONFIG.md | BSD-2-Clause | `limine.conf` syntax, `bios-install`, xorriso command |
| `limine` crate 0.6.5 | https://crates.io/crates/limine, repo https://github.com/robotman2412/limine-boot-rust | MIT OR Apache-2.0 | Boot protocol requests |
| musl 1.2.5 | https://musl.libc.org/releases/musl-1.2.5.tar.gz (+ .asc; GPG key 8364 8929 0BB6 B70F 99FF DA05 56BC DB59 3020 450F verified 2026-12-01; SHA-256 a9a118bbe84d8764da0ea0d28b3ab3fae8477fc7e4085d90102b8596fc7c75e4) | MIT | C library for user programs and VICE (ADR 0017) |
| LLVM 18.1.3 source (libc++, libc++abi, libunwind) | https://github.com/llvm/llvm-project/releases/download/llvmorg-18.1.3/llvm-project-18.1.3.src.tar.xz (+ .sig; GPG key 474E 2231 6ABF 4785 A88C 6E8E A2C7 94A9 8641 9D8A, Tom Stellard, verified 2026-12-01, key expired since; SHA-256 2929f62d69dec0379e529eb632c40e15191e36f3bd58c2cb2df0413a0dc48651) | Apache-2.0 WITH LLVM-exception | C++ runtime for user programs (reSID) (ADR 0017) |
| VICE testprogs (66 programs from CPU/64doc, CPU/Acid800, CPU/asap, CIA/ciavarious, CIA/irqdelay, VICII/spritecollisions; list and options from `testbench/x64sc-testlist.txt`) | https://svn.code.sf.net/p/vice-emu/code/!svn/bc/46462/testprogs/ (SVN revision 46462, checked 2026-12-01; every file pinned by SHA-256 in `xtask/src/testprogs.rs`). The SourceForge web pages block automated access; the SVN server doesn't. The GitHub mirror VICE-Team/svn-mirror carries only the emulator, not testprogs | **No licence statement** in the repository (various authors) | **Test pipeline only**: downloaded into the cache by xtask, never committed, only in test images (which also contain ROMs and are never published) (ADR 0018) |
| zlib 1.3.1 | https://github.com/madler/zlib/releases/download/v1.3.1/zlib-1.3.1.tar.gz (+ .asc; GPG key 5ED4 6A67 21D3 6558 7791 E2AA 783F CD8E 58BC AFBA, Mark Adler, verified 2026-12-01; SHA-256 9a93b2b7dfdac77ceba5a558a580e74667dd6fede4585b91eefb60f03b72df23). zlib.net's own download link was 404 on 2026-12-01 | Zlib | Linked into VICE x64sc (compressed images, snapshots) (ADR 0018) |
| curl 8.23.0 | https://curl.se/download/curl-8.23.0.tar.gz (+ .asc; GPG key 27ED EAF2 2F3A BCEB 50DB 9A12 5CC9 08FD B71E 12C2, Daniel Stenberg, from https://daniel.haxx.se/mykey.asc, good signature 2026-12-02; SHA-256 e3de77cfa6367083c776a26647fc9f633b538c06c3baa73d931a252ac8f72b49, matches https://curl.se/info) | curl (MIT/X derivative) | libcurl linked into VICE x64sc for the WiC64 emulation (docs/vice-features.md F2) |
| Mbed TLS 3.6.8 (LTS) | https://github.com/Mbed-TLS/mbedtls/releases/download/mbedtls-3.6.8/mbedtls-3.6.8.tar.bz2 (no GPG signature published; SHA-256 bc54b818e87f49c0b3281dd85d24adaede0e63b4e822e3fbd49c005a38b9595b, matches the release's mbedtls-3.6.8-sha256sum.txt, 2026-12-02) | Apache-2.0 OR GPL-2.0-or-later (we use it under GPL-2.0-or-later, like VICE) | TLS for libcurl (WiC64 HTTPS, F3) |
| Limine protocol header `limine.h` | https://raw.githubusercontent.com/limine-bootloader/limine-protocol/trunk/include/limine.h (checked 2026-12-01) | 0BSD | Layout of `struct limine_file`. **The `limine` crate 0.6.5 lacks the `unused` u32 after `media_type`**, so its `partition_index`/GUID fields are misplaced; `kernel/src/boot.rs` reads those by the header's offsets (Phase 4b) |
| dosfstools (`mkfs.fat`, `fsck.fat`) 4.2, mtools 4.0.43, gdisk (`sgdisk`) 1.0.10 | Ubuntu 24.04 packages | GPL-3.0 (tools only, not shipped) | Reference implementations the `fat32`/`gpt` host tests check against (ADR 0013) |
| limine-boot-demo | https://github.com/robotman2412/limine-boot-demo | MIT (per file SPDX) | Reference for the 0.6 API and the linker-script layout (reimplemented, not copied) |
| Limine Rust template (SPEC's `limine-rust-barebones`) | **moved:** https://github.com/limine-bootloader/limine-rust-barebones → https://github.com/jasondyoungberg/limine-rust-template | 0BSD | Reference for the GPT/mtools image recipe |
| Limine boot protocol spec | https://github.com/limine-bootloader/limine-protocol (`PROTOCOL.md`; moved out of the main Limine repo) | 0BSD | Base revision 3–6 rules: HHDM coverage, RSDP virtual in rev ≥4, memmap guarantees, module/framebuffer structs (Phase 1) |
| `png` crate 0.18 | https://github.com/image-rs/image-png | MIT OR Apache-2.0 | xtask: decode/encode screenshots (Phase 1) |
| VICE C64 palette | `vice/data/C64/colodore.vpl` (VICE 3.10) | GPL-2.0-or-later (VICE data) | The 16 RGB values of the test pattern (`shared/testpattern`) |
| reSID envelope numbers (the SDK site's SID envelope page and diagram) | `vice/src/resid/envelope.cc` (VICE 3.10, reSID by Dag Lem): the 16 rate periods and the exponential steps at levels 93, 54, 26, 14, 6 | GPL-2.0-or-later (VICE); only the measured facts are used, no code | `docs/sdk/assets/tools.js` (`L.RATE`, `L.downPeriods`), `xtask/src/site/diagrams.rs` (ADR 0080 addendum 2) |
| Rufus | https://rufus.ie | GPL-3.0 (tool, not shipped) | USB stick procedure, `docs/usb-stick.md` |
| balenaEtcher | https://etcher.balena.io | Apache-2.0 (tool, not shipped) | USB stick procedure, `docs/usb-stick.md` |
| `x86_64` crate 0.15.5 | https://github.com/rust-osdev/x86_64 | MIT OR Apache-2.0 | GDT/TSS/IDT structures, page-table mapper, control registers (Phase 2) |
| `spin` 0.12.3 | https://codeberg.org/zesterer/spin (moved from GitHub) | MIT | Spin locks, `Once` (Phase 2) |
| `font8x8` 0.3.1 | https://gitlab.com/saibatizoku/font8x8-rs | MIT (glyphs from the public-domain font8x8 by Daniel Hepper) | Panic screen + debug console text. **Not** the C64 charset (that is a copyrighted ROM) |
| `linked_list_allocator` 0.10.6 | https://github.com/phil-opp/linked-list-allocator | MIT OR Apache-2.0 | Kernel heap (Phase 2b) |
| `acpi` crate 6.1.1 | https://github.com/rust-osdev/acpi | MIT OR Apache-2.0 | ACPI tables: MADT, HPET, MCFG, FADT/PM timer (Phase 2c). **Bug:** features `alloc` without `aml` don't compile (`AcpiError::Aml` references the `aml` module), so `aml` is enabled (ADR 0008) |
| `log` 0.4 | https://github.com/rust-lang/log | MIT OR Apache-2.0 | Logging facade used by `acpi`; kernel backend in `klog.rs` |
| `serde_json` | https://crates.io/crates/serde_json | MIT OR Apache-2.0 | xtask: parse `cargo --message-format=json` |
| VICE 3.10 | https://vice-emu.sourceforge.io/ (local copy: release tarball in `vice/`) | GPL-2.0-or-later (`vice/COPYING`); bundled ROMs are not ours to redistribute | Emulator (Phase 9) |
| VICE 3.10 for Windows (where users get the ROMs, ADR 0035) | https://vice-emu.sourceforge.io/ → *Download* → *Binary distributions* → *Windows*: "VICE 3.10 (64bit GTK3)" = https://sourceforge.net/projects/vice-emu/files/releases/binaries/windows/GTK3VICE-3.10-win64.zip/download (47.3 MB, 2025-12-24), "(64bit SDL2)" = `SDL2VICE-3.10-win64.zip` (41.1 MB); folder https://sourceforge.net/projects/vice-emu/files/releases/binaries/windows/ (all HTTP 200, checked 2026-12-11). Zip layout (`GTK3VICE-3.10-win64\C64`, `\DRIVES` with the ROMs next to `bin\`) from `vice/src/arch/gtk3/make-bindist_win32.sh`; the web pages don't describe it | GPL-2.0-or-later; the ROMs in it are Commodore's/Cloanto's, not redistributed by VICEBOOT | README.md step 2: the user copies `C64` and `DRIVES` onto the stick |
| Screenshots in `docs/images/` (README.md, README.de.md, docs/usb-stick.md) | Taken by the test suite (`qemu-release-vicewin-usb-uefi`, `qemu-vice-settings-menu-uefi-menu` and `-real`, `qemu-release-noroms-uefi`, `qemu-nonic-uefi`, `qemu-debug-console-uefi`), QEMU at 1280×800, 2026-12-11; the two menu pictures 2026-12-29 | Our own output; the C64 and menu screens show text drawn with the C64 character set, as any C64 screenshot does (pictures, not ROM files) | Showing users what to expect |
| mist64/c64rom | https://github.com/mist64/c64rom @5af165d (submodule) | **no license file**; Commodore-copyrighted | Reference only (ADR 0004) |
| mist64/dos1541 | https://github.com/mist64/dos1541 @d7622f3 (submodule) | **no license file**; Commodore-copyrighted | Reference only (ADR 0004) |
| rustup | https://sh.rustup.rs | MIT OR Apache-2.0 | SETUP.md |
| OVMF / SeaBIOS / QEMU | Ubuntu 24.04 packages `ovmf` (2024.02), `seabios`, `qemu-system-x86` 8.2.2 | BSD-2-Clause-Patent / LGPL-3.0 / GPL-2.0 | Test pipeline (not shipped) |

## Listed in SPEC, checked, not used yet

| Resource | Status 2026-11-30 | Note |
|---|---|---|
| https://github.com/rust-osdev/bootloader | 200 | Alternative, rejected (ADR 0001) |
| https://github.com/mrk-its/rust-mos | 200 | Step 2 |
| https://github.com/llvm-mos/llvm-mos-sdk | 200 | Step 2 |
| https://github.com/kassane/rust-mos-examples | 200 | Step 2 |
| https://bitbucket.org/ptv_claus/cc1541 | **404**; `PTV_Claus/cc1541` **410** (2026-12-15) | Gone from Bitbucket; Debian/Ubuntu package `cc1541` 4.2, docs https://www.acoustic-velocity.com/cc1541/. Not needed: `cargo-c64` has its own D64 writer (ADR 0044) |
| https://github.com/smoltcp-rs/smoltcp | 200 | Phase 7: used as crate smoltcp =0.14.0 (crates.io), license **0BSD** (checked 2026-12-01, ADR 0016) |
| https://vice-emu.sourceforge.io/vice_13.html | 403 (bot block) | Binary monitor docs, Phase 9; also in `vice/doc/` locally |
| https://github.com/KimJorgensen/KungFuFlash | 200 | Phase 10/11; license to record then |
| https://sourceforge.net/p/opencbm/ | 403 (bot block) | Mirror https://github.com/zeldin/OpenCBM is 200; cloned 2026-12-28. **GPL-2.0-or-later** (`opencbm/COPYING` and the file headers), the same as our kernel. Source of the xum1541 and XU1541 protocol facts in `shared/iecbridge` (files listed in ADR 0031 addendum 1); no code copied. Read again 2026-12-28 for `docs/protocols/iec-bridge-advanced.md`: `xum1541/xum1541_types.h` (fast protocols, capability bits), the firmware folder's file list, `xum1541/README.txt` (via a summary). **Code copied, 2026-12-29 (ADR 0085):** `opencbm/libd64copy/s2.a65` (Michael Klein, 1999) and `opencbm/libd64copy/turboread1541.a65` (Joe Forster/STA, 1994-2004), unchanged, from the clone's commit `c79cd63c446dbe394089299c6610804d9ec3e80f` into `shared/iecbridge/drivecode/`. These two files are **BSD-3-Clause** (their headers; text in `shared/iecbridge/drivecode/LICENSE`, named in `THIRD-PARTY-NOTICES.txt`), not GPL like the rest of OpenCBM. Both were read line by line first; they run in the 1541, not on the PC. Read for it, nothing copied: `xu1541/firmware/{main,xu1541,s2}.c`, `opencbm/libd64copy/s2.c`, `opencbm/lib/plugin/xu1541/`. Read 2026-12-29 for ADR 0086, nothing copied but eight 16-bit numbers (facts about Commodore's and third-party drive ROMs): `opencbm/lib/detect.c` (which bytes at `$FF40` name which drive), `xu1541/firmware/xu1541.c` again (EOI on the last byte of every write request, the 20 s wait for a listener, the line polarity of `IEC_POLL`) |
| https://docs.rs/crate/xum1541 | 200 (→ /latest) | Phase 11 |
| https://github.com/mlund/mos-hardware | 200 | Step 2 |
| https://github.com/mist64/c64ref | 200 | Step 2 |
| https://c64lib.github.io/ and c64lib/{common,chipset,text,copper64} | 200 | Step 2 |
| https://cadaver.github.io/rants/ | **404** (the index); the articles are there | See "Effects, loaders, crunchers" |
| https://codebase64.org | **redirects to an unrelated domain (`xoilaczdz.cc`)** | **Domain looks hijacked. Do not use.** The wiki is now at https://codebase.c64.org/ (see below) |
| https://bitbucket.org/magli143/exomizer | 200 | Step 2 |
| https://github.com/tonysavon/TSCrunch | 200 | Step 2 |
| https://github.com/einar-saukas/ZX0 | 200 | Step 2 |
| https://github.com/bboxy/bitfire | 200 | Step 2 |
| https://linusakesson.net/software/spindle/ | 200 (→ v3.php) | Step 2 |
| https://csdb.dk | 200 | Step 2 |

## Step 2: C64 Rust SDK (ADR 0036), checked 2026-12-11

| What | Source | License | Used for |
|---|---|---|---|
| rust-mos-sync 1.100.1 | https://github.com/4w50m3d3v516n3r/rust-mos-sync (fork of sbechet/rust-mos-sync, itself of rust-lang/rust), release `v1.100.1-mos.5` (2026-12-18; mos.2 and mos.4 before it): `rust-mos-stable-x86_64-unknown-linux-gnu.tar.xz` (544559984 bytes, SHA-256 `1f313ef9…b0bb`), `rust-mos-stable-x86_64-pc-windows-msvc.tar.xz` (545007820 bytes, `14a95b18…e089`), as GitHub publishes them and as the release's `.sha256` files say; pinned in `cargo-c64/src/toolchain.rs` (ADR 0076, checked 2026-12-18) | Apache-2.0 / MIT | Rust compiler with the target `mos-unknown-none` (LLVM-MOS 23), `core`/`alloc` sources included |
| llvm-mos-sdk v23.2.0 | https://github.com/llvm-mos/llvm-mos-sdk/releases/tag/v23.2.0 (2026-09-06): `llvm-mos-linux.tar.xz` (SHA-256 `4d6c9f18…9e61`), `llvm-mos-windows.7z` (`95d12222…4355`), as published | Apache-2.0 WITH LLVM-exception (llvm-mos); SDK libraries per its LICENSE | `mos-c64-clang` (linker, C64 link script, BASIC `SYS` header, crt0, libc); the SDK rust-mos-sync's release is tested with (ADR 0076) |
| rust-mos 1.87.0-dev (until ADR 0076) | https://github.com/mrk-its/rust-mos (fork of rust-lang/rust; last commit 2025-03-10), release `rust-mos-ubuntu-24.04` (2025-03-11): `rust-1.87.0-dev-x86_64-unknown-linux-gnu.tar.gz` (178583271 bytes, SHA-256 `72ccb3c8…6d36`), `rust-src-1.87.0-dev.tar.gz` (6863960 bytes, `2133c551…baf6`); no checksums published, ours pinned in `cargo-c64/src/toolchain.rs` | Apache-2.0 / MIT | Rust compiler with the target `mos-unknown-none` (LLVM 20) |
| compiler-builtins for MOS | https://github.com/mrk-its/compiler-builtins branch `mos-0.1.148` (commit `4505c7df`, pinned in rust-src's `library/Cargo.lock`) | MIT / Apache-2.0 | Fetched by `-Zbuild-std`; compiled into every program |
| llvm-mos-sdk v23.4.0 (until ADR 0076) | https://github.com/llvm-mos/llvm-mos-sdk/releases/download/v23.4.0/llvm-mos-linux.tar.xz (2026-10-26, SHA-256 `0b1dbc8a…00c1` as published) | Apache-2.0 WITH LLVM-exception (llvm-mos); SDK libraries per its LICENSE | `mos-c64-clang` (linker, C64 link script, BASIC `SYS` header, crt0, libc) |
| `mrkits/rust-mos` Docker image | https://hub.docker.com/r/mrkits/rust-mos (only `latest`, updated 2–3 years ago) | — | **Not used** (older than the prebuilt release) |
| Rust upstream platform support | https://doc.rust-lang.org/nightly/rustc/platform-support.html | — | No 6502 target upstream (checked 2026-12-11) |
| mos-hardware | https://github.com/mlund/mos-hardware (main `425eb7df`, 2025-08-22) and crate 0.4.0 (https://static.crates.io/crates/mos-hardware/mos-hardware-0.4.0.crate, SHA-256 `a42eeee4c7ef482a981433df7c4bb055e6a359e1db416a1b1a72594de3c5559a`) | MIT OR Apache-2.0 (Cargo.toml; file headers say Apache-2.0) | Evaluated, **not used**: doesn't build with rust-mos 1.87 + llvm-mos-sdk v23.4.0 in any configuration (ADR 0037) |
| bitflags 2.13.2 | https://crates.io/crates/bitflags (`default-features = false`) | MIT OR Apache-2.0 | Bit registers in `c64-sys` |
| c64ref | https://github.com/mist64/c64ref (commit `d9e288a9`, 2026-12-01; `src/kernal/`, `src/c64disasm/`, `src/c64mem/`, `src/c64io/` text data) | BSD-2-Clause | I/O map for `c64-sys` (checked against it, nothing copied); KERNAL and BASIC addresses for `c64-kernal` (looked up, no text copied; the table is checked against `c64-rom-src/`, ADR 0043) |
| c64lib common, chipset, text, copper64 | https://github.com/c64lib/common, /chipset, /text, /copper64 (KickAssembler libraries; latest 0.5.0 / 0.5.0 / 0.5.0 / 0.6.0) | MIT (all four) | all ported (ADRs 0045 to 0048, `c64-rs/c64lib-common`, `c64-rs/c64lib-text`, `c64-rs/c64lib-copper64`, `docs/c64lib-coverage.md`) (SPEC §6). Licence texts read 2026-12-19 from `https://raw.githubusercontent.com/c64lib/{common,chipset,text,copper64}/master/LICENSE` (MIT; c64lib and Maciej Małecki), kept in `c64-rs/LICENSE-C64LIB` for the SDK in releases (ADR 0078) |
| RECOIL 6.4.5 | https://recoil.sourceforge.net/ (source from SourceForge, fetched 2026-12-13) | GPL-2.0 | read only: the positions of dots and colours in C64 picture files (ADR 0049). No code taken |
| VICE debug cartridge, userport printer | `vice/src/c64/cart/debugcart.c`, `vice/src/printerdrv/interface-userport.c` (VICE 3.10) | GPL-2.0-or-later (VICE) | Test exit codes (`$D7FF`) and test log (CIA 2 port B + PA2 strobe; `-userportdevice 1` must come after the printer options) |

## HD Audio reference (ADR 0023, 0024), checked 2026-12-03

Read for register values and the order of Intel-specific steps only; no code copied (Linux is
GPL-2.0, compatible with our GPL-2.0 VICE port anyway).

| URL | Status | Used for |
|---|---|---|
| https://raw.githubusercontent.com/torvalds/linux/master/sound/hda/controllers/intel.c | 200 | Intel PCI table (RPL-S/ADL-S as `AZX_DRIVER_SKL`), TCSEL, NOSNOOP (0x78 bit 11), CGCTL (0x48 bit 6), `intel_init_lctl`, `intel_ml_lctl_set_power`, `intel_get_lctl_scf` |
| https://github.com/torvalds/linux/blob/master/include/sound/hda_register.h | 200 | LLCH 0x14, capability header fields, multi-link IDs and offsets, LCTL SCF/SPA/CPA |
| https://github.com/torvalds/linux/blob/master/sound/hda/core/controller.c | 200 | `snd_hdac_bus_parse_capabilities` (capability list walk) |
| `/usr/share/misc/pci.ids` (Ubuntu 24.04 `pci.ids` package) | local | `8086:7a50` = Raptor Lake High Definition Audio Controller |

## Network reference (ADR 0025), checked 2026-12-03

| What | Source | License | Used for |
|---|---|---|---|
| Linux Realtek driver `r8169_main.c` | https://raw.githubusercontent.com/torvalds/linux/master/drivers/net/ethernet/realtek/r8169_main.c (HTTP 200, read 2026-12-03) | GPL-2.0-only (SPDX header) | Register facts only, no code copied: `MISC` 0xF0 / `RXDV_GATED_EN` bit 19 and where it is opened (`rtl_hw_start_8168g`, `_8168h_1`, `_8168ep`, `_8117`, `_8125_common`), `rtl_init_rxcfg` values per chip family, `rtl_hw_start` order. Re-read 2026-12-05 (ADR 0025 addendum 11): `rtl8169_cleanup` (VER_40+: `rtl_rx_close`, `rtl_enable_rxdvgate` with `rtl_wait_txrx_fifo_empty`, `rtl_hw_reset`), `rtl_reset_work`/`rtl8169_up`/`rtl_open` order, `e_info_8168h_1` and `rtl_ephy_*` (EPHYAR 0x80), DLLPR 0xD0 / MISC_1 0xF2 / Config3 0x54 bits, `rtl_set_aspm_entry_latency` (config byte 0x70F = 0x27), `rtl_set_eee_txidle_timer` (OCP 0xE048 = MTU + 46) |
| smoltcp 0.14 DHCPv4 `RetryConfig` defaults | crates.io source of the pinned smoltcp 0.14.0 | 0BSD | DISCOVER every 10 s by default; VICEBOOT sets 2 s |
| smoltcp 0.14.0 crate, vendored | https://static.crates.io/crates/smoltcp/smoltcp-0.14.0.crate (HTTP 200, 2026-12-06, sha256 `b6f8b28ad56c6e35524a37dd492af5d1a47e31e1a4d175cd12f89c075f01980f`, same as the cargo cache) | 0BSD (`LICENSE-0BSD.txt` in the crate) | `kernel/vendor/smoltcp-0.14.0/`, unchanged except `RTTE_MIN_RTO` 1000 → 200 ms (ADR 0029) |
| musl 1.2.5 `res_msend.c`, `resolvconf.c` | the pinned musl tarball (ADR 0017) | MIT | Resolver timeout 5 s / 2 attempts, `options timeout:/attempts:`, 127.0.0.1 without a nameserver |
| RFC 8439 "ChaCha20 and Poly1305 for IETF Protocols" | https://www.rfc-editor.org/rfc/rfc8439 (HTTP 200, read 2026-12-05) | IETF Trust, BCP 78 (document); the algorithm is free to implement | `shared/chacha` written from the section 2.3 description (no code copied); the section 2.3.2 and A.1 #1 block vectors are data in its host tests (ADR 0028 N6) |

## Project license, checked 2026-12-07

| What | Source | License | Used for |
|---|---|---|---|
| GNU General Public License, version 2 (text) | https://www.gnu.org/licenses/gpl-2.0.txt (fetched 2026-12-07, 338 lines) | verbatim copying allowed (FSF) | root `LICENSE` (ADR 0004 addendum 1) |

## SID files and music programs (ADR 0053), checked 2026-12-14

Read for the file format and how the exported players are called; no code and no music copied. The test tune and the
example's tune are our own.

| What | Source | License | Used for |
|---|---|---|---|
| HVSC "SID file format" | https://kohina.duckdns.org/HVSC/C64Music/DOCUMENTS/SID_file_format.txt (HTTP 200) | no licence stated (document) | The header of PSID version 1 to 4 and RSID, the meaning of `speed`, `flags` and the SID addresses |
| GoatTracker 2.72 `readme.txt` | https://raw.githubusercontent.com/leafo/goattracker2/master/readme.txt (HTTP 200) | GPL-2.0 (program) | Start = init, start + 3 = play; start address and two zero page addresses are chosen at the export (F9) |
| SID-Wizard 1.9 user manual | https://raw.githubusercontent.com/anarkiwi/sid-wizard/HEAD/native/manuals/SID-Wizard-1.9-UserManual.txt (HTTP 200) | "WTF-licensed" by its README | Start = init, start + 3 = play; SID-Maker asks for the address |
| sidreloc | https://www.linusakesson.net/software/sidreloc/index.php (HTTP 200) | MIT | Recommended in the documentation: moves finished tunes to another address. Not used by us, not tried |

## Disk drives (ADR 0054), checked 2026-12-14

Read to find out how a drive that isn't a 1541 answers; no code copied. The 1541's own behaviour comes from `1541-rom-src/`.

| What | Source | License | Used for |
|---|---|---|---|
| SD2IEC firmware: `README`, `doscmd.c`, `errormsg.c` | https://raw.githubusercontent.com/iszell/sd2iec/master/README (HTTP 200) | GPL-2.0 | `X?` makes it tell its version; `M-R` of the ROM's drive number is answered as a 1541 does |
| 1541 Ultimate documentation | https://1541u-documentation.readthedocs.io/en/latest/howto/mm_drive.html | not stated (document) | Its drives are emulated 1541, 1571 or 1581, so they call themselves that |

## Effects, loaders, crunchers (S8), checked 2026-12-15

Licenses read in the sources themselves (Exomizer: header of `exodecrs/exodecrunch.s` and `src/exo_main.c`; Spindle:
`COPYING` in `spindle-3.1.zip`; Bitfire: `LICENSE` and the headers of `loader/*.asm`). Code without a license is only read,
never copied: we write our own from understanding (SPEC §6).

| What | Source | License | Use |
|---|---|---|---|
| Codebase64 wiki | https://codebase.c64.org/ (200; its own pages name it Codebase64, DokuWiki) | **none stated** for the code | Reading only |
| VIC-II article, Christian Bauer | https://cebix.net/VIC-Article.txt (200, the author's own site; also https://ist.uwaterloo.ca/~schepers/MJK/ascii/VIC-Article.txt) | **none stated** | Reading only: timing, bad lines, borders, sprites, FLI, DMA delay (3.7.2, 3.14.3, 3.14.6); the model of the SDK site's raster time calculator (`docs/sdk/assets/tools.js`) |
| Safe VSP, Linus Åkesson (2013) | https://linusakesson.net/scene/safevsp/index.php (200, checked 2026-12-15) | **none stated** | Facts only: why VSP corrupts the bytes at `$xx07` ... `$xxFF`, and how demos protect them (`docs/effects/vsp.md`, ADR 0066) |
| VSP Lab V1.1, lft (Linus Åkesson, 2013) | https://csdb.dk/release/?id=120810 (200, checked 2026-12-15) | **none stated** | Not used, not run; its page and users' comments read: errors differ per machine and power-on |
| C=Hacking #6, "The Demo Corner: DYCP", Pasi 'Albert' Ojala (1991–92), on Codebase64 | https://codebase.c64.org/doku.php?id=magazines:chacking6 (200, checked 2026-12-15) | the magazine may be passed on whole and free for non-profit use; articles: ask their authors | Facts only: DYCP's band of characters per column (ADR 0067); no code taken |
| C=Hacking #7, tech-tech, Pasi 'Albert' Ojala, on Codebase64 | https://codebase.c64.org/doku.php?id=magazines:chacking7 (200, checked 2026-12-15) | as #6 | Facts only: a character set per 8 dots, changed in every line with `$D018` (ADR 0070); no code taken |
| DYSP with `$D017` stretching, and with a cycle table; tech-tech with FLI; Compyx | https://codebase.c64.org/doku.php?id=base:dysp_d017, `id=base:dysp_cycle_table`, `id=base:techtech_fli` (200, checked 2026-12-15) | **none stated** | Facts only: how DYSPs keep the side border open with sprites (ADR 0068 names both ways as alternatives); the FLI tech-tech (14 screens, a bad line in every line) as ADR 0070's alternative; no code taken |
| A letter per sprite on a sine, Mace | https://codebase.c64.org/doku.php?id=base:waving_sprite_scroll (200, checked 2026-12-15) | **none stated** | Reading only (S8i) |
| Codebase64's index of demo effects | https://codebase.c64.org/doku.php?id=vic:demo_programming (200, checked 2026-12-15; `base:demo_programming` no longer exists) | **none stated** | Reading only: it has 1×1 scrollers, DYCP, tech-tech, plasma, vectors, but no scroller that waves dot column by dot column (ADR 0069 is our own design) |
| Plasma routines on Codebase64: Testicle (plasma under a proportional font, 1995; AFLI plasma), Cruzer (colour-cycle plasma with sprites; copper-style FLI plasma, 2002-2004) | https://codebase.c64.org/doku.php?id=base:proportional-charset-noter_with_plasma-effect, `id=base:afli-plasma`, `id=base:colorcycleplasma`, `id=base:copper_style_fli_plasma` (200, checked 2026-12-16) | **none stated** | Facts only: sums of sine tables per cell, colour lookups (ADR 0071); no code taken |
| Codebase64's pages near a rotozoomer: twisters, x-rotators and waving carpets with 2nd-line FLI, Bitbreaker; 8× character zooms; the perspective disco floor | https://codebase.c64.org/doku.php?id=base:twisters_x-rotators_and_waving_carpets, `id=base:8x_scale_charset_scrolling_message`, `id=base:realtime_8x_char_zoom`, `id=base:discofloor_scroller_as_being_used_in_aechzzeit` (200, checked 2026-12-16; `base:rotozoomer` and `base:rotator` don't exist) | **none stated** | Reading only: none is a rotozoomer; ADR 0072 is our own design |
| C64 graphics file formats, "c64 grafix files specs list v0.03" by groepaz/hitmen | https://codebase.c64.org/doku.php?id=base:c64_grafix_files_specs_list_v0.03 (200, checked 2026-12-15) | **none stated** | Facts only: the layouts of FLI Graph 2.2 (`.bml`) and AFLI-editor 2.0 (`.afl`) that `fx::Fli` reads (ADR 0064); no code taken |
| Codebase64 on vectors: Bitbreaker's polygon filler, sprite vectors, lines, 3D rotation, perspective and backface culling; JackAsser's and Repose's multiplications; Hein's Bresenham | https://codebase.c64.org/doku.php?id=base:filling_the_vectors, `id=base:spritevectors`; https://codebase64.com/doku.php?id=base:lines, `id=base:3d_rotation`, `id=base:perspective`, `id=base:backface_culling`, `id=base:seriously_fast_multiplication`, `id=base:fastest_multiplication_2026`, `id=base:bresenham_s_line_algorithm_2`, `id=base:dots_and_plots` (all 200, checked 2026-12-16; codebase64.com shows the same wiki, without saying it is its new home). **Not codebase64.org**: that domain answered with a 301 to an unrelated site on 2026-12-16, not followed | **none stated** | Facts only: edges stepped with `sbc dy : bcs : adc dx`, unrolled, self-modifying (ADR 0073); no code taken |
| Bresenham's line algorithm, Wikipedia | https://en.wikipedia.org/wiki/Bresenham%27s_line_algorithm (200, read 2026-12-16) | CC BY-SA 4.0 (text) | Facts only: the integer form of the error (ADR 0073); no text taken |
| Sprite multiplexing, Cadaver (Lasse Öörni) | https://cadaver.github.io/rants/sprite.html (200; the index `/rants/` is 404) | **none stated** | Reading only |
| c64gameframework, Cadaver | https://github.com/cadaver/c64gameframework (200) | MIT text, "Copyright (c) 2018-2026 Lasse Öörni" | Reference (multiplexer, loader) |
| ZX0, Einar Saukas | https://github.com/einar-saukas/ZX0 (200) | BSD-3-Clause (compressor); the decompressors free, with a credit in the documentation | **Used** (ADR 0060): its compressor translated into `cargo-c64/src/zx0.rs` (notice in `cargo-c64/LICENSE-ZX0`); the format unpacked by our own 6502 code in `c64-crunch`, credited in its documentation |
| Bitfire, Tobias Bindhammer (bboxy) | https://github.com/bboxy/bitfire (200); IRQ loader, drive code, packer `dali` (ZX0 format via salvador) | BSD-3-Clause | Candidate for `c64-loader` / `c64-crunch` |
| TSCrunch, Antonio Savona | https://github.com/tonysavon/TSCrunch (200) | Apache-2.0 | Candidate for `c64-crunch` (fast decrunching) |
| Exomizer, Magnus Lind | https://bitbucket.org/magli143/exomizer (git clone works; the web page needs JavaScript) | zlib-style (decruncher: plus "names may not be used to endorse") | Candidate for `c64-crunch` (best ratio) |
| Spindle 3.1, Linus Åkesson | https://linusakesson.net/software/spindle/v3.php, download https://hd0.linusakesson.net/files/spindle-3.1.zip | MIT (`src/`); `template/` public domain | Reference (loader, linking); read for ADR 0061: two bits per ATN edge (`README`), other drives kept quiet by `src/silence.s` |
| Spindle Operator's Handbook rev. 2 (Spindle 3.1), Linus Åkesson | http://linusakesson.net/software/spindle/v3manual.pdf (200; text taken out of the PDF here, for reading) | as Spindle: "Go ahead and use this in your demos!", formal terms in `COPYING` | Read for ADR 0074: a part's lifecycle (prepare, setup, interrupt, main, fadeout, cleanup), script conditions, music synchronisation |
| Pepto, "Calculating the color palette of the VIC II" (v1, Feb 2017) | https://www.pepto.de/projects/colorvic/ (200) | none stated | Read for ADR 0074: luminance levels of the 16 colours, first and later VIC revisions (`demo::darker`) |
| Sparkle 2, Sparta | https://github.com/spartaomg/Sparkle2 (200) | **none stated** | Reading only |
| Krill's loader | CSDb releases, latest seen: https://csdb.dk/release/?id=226124 (v194, 2022) | **none stated** on the release page | Not used |

## Expansion memory: REU and GeoRAM (ADR 0081), checked 2026-12-20

| What | Source | License | Use |
|---|---|---|---|
| "Programming the Commodore REUs", Richard Hable, C=Hacking #8 (copy on the ReplayResources wiki) | https://ar.c64.org/wiki/Programming_the_Commodore_REUs_C%3DHacking_Issue_8.txt (200, checked 2026-12-20) | **none stated** | Facts only: registers `$DF00`–`$DF0A`, the `$FF00` trigger, one byte per cycle, detection through `$DF02`–`$DF05`, size found by trying banks; RAMDOS kept 256 bytes resident and swapped its 8 KB driver in, slow for sequential access; SWAP half as fast as a copy (ADR 0083 addendum 2) |
| REU register chart (zimmers.net archive, mirror) | https://mirrors.archeobits.com/commodore/www.zimmers.net/anonftp/pub/cbm/documents/chipdata/reu.registers (200, checked 2026-12-20) | **none stated** | Facts only: status bits 7–5 clear when read; command bit 4 = `$FF00` decode off |
| GeoRAM, C64-Wiki | https://www.c64-wiki.com/wiki/GeoRAM (200, checked 2026-12-20) | GFDL (text) | Facts only: `$DFFF` selects the 16 KB block, `$DFFE` the page in it, both write-only; sizes 512 KB to 4 MB; no text taken |
| VICE's REU and GeoRAM emulation | `vice/src/c64/cart/reu.c`, `georam.c` (in this repository) | GPL-2.0 | Reading only: how sizes wrap (1700 at 128 KB, 1764 without memory in banks 4–7, 512 KB, larger ones at their size), GeoRAM's block register modulo the size; options `-reu -reusize`, `-georam -georamsize` for the tests |
