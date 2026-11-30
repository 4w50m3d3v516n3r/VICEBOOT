# ADR 0012: Storage: VFS with mount table, ramdisk as a ustar Limine module

Status: accepted, 2026-11-30 (Phase 4a; 4b extends it)

## Decisions

1. **The ramdisk is one ustar archive** (`/boot/ramdisk.tar`, Limine module string
   `viceboot-ramdisk`), mounted read-only at `/`. Everything VICE needs to start (ROMs, VICE data
   files, config defaults) is inside, so VICE boots even on a PC where no storage driver works.
   - ustar: simple (512-byte headers), standard tools can list/extract it, and file data can be used
     in place (zero copy). Our own ~150-line reader/writer in `shared/ustar`, host-tested both ways and
     against GNU tar, strict about checksums and sizes (the archive is input data).
   - One archive instead of one Limine module per file: `limine.conf` doesn't change when files are
     added, and Limine loads one file instead of hundreds.
   - Limine places modules in "executable and modules" memory, which is never reclaimed, so the
     filesystem borrows file data directly from it.
2. **VFS: mount table, longest prefix wins.** Filesystems implement a small trait (`metadata`,
   `read_dir`, `open` → `File` with `read_at`/`write_at`/`set_len`/`sync`, `create_dir`, `remove`,
   `rename`). Offsets are explicit; the Phase 8 syscall layer keeps file positions. Paths are
   absolute, normalized (`.`/`..`/`//`), UTF-8.
3. **ROMs come from `roms/` (git-ignored) and are verified at build time.** Known file names must
   match the original Commodore revision (size + SHA-1, `xtask/src/roms.rs`), or the build stops:
   a damaged ROM gives a C64 that fails in subtle ways. Unknown files are included with a note.
   Images that contain ROMs are local build outputs and must not be published.
4. **4b plan:** block-device trait (AHCI, NVMe, USB mass storage), GPT parsing, FAT32 read/write
   mounted over the ramdisk paths that must be writable (`/config`, `/disks`, `/logs`); the ramdisk
   stays as the fallback for read-only defaults. Crate vs. own FAT32 code: decided in 4b (own ADR).

## Testing

- Host: `ustar` round trip, GNU tar reads our archives, corrupt archives (checksum, magic, truncated
  header, truncated data, oversized size field, unsupported type) are rejected; ROM verification
  accepts VICE's ROMs and rejects one-bit and one-byte-short copies.
- Kernel (`tests/fs.rs`, QEMU BIOS + UEFI): every byte of the `/selftest` fixture (empty file,
  exactly one block, odd size, 300 KB, deep path, a path longer than ustar's 100-byte name field),
  partial reads/EOF, directory listings, path normalization, error codes, read-only refusals, nested
  mounts, corrupt archive rejection.
- Every boot test requires `fs.mount: / ramfs` in the boot report.

## Alternatives

- cpio (newc): equally simple, but no standard way to see it on Windows; ustar opens in 7-Zip.
- FAT image as module: needs the FAT driver before anything can be read; ustar is far simpler.
- One Limine module per file: config churn, slower boot with many files.
