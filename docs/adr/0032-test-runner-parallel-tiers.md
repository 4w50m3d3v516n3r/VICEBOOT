# ADR 0032: Test runner: images on the WSL disk, parallel cases, test tiers

Status: accepted, 2026-12-07 (owner request: the suite takes too long; measure first, then speed
it up without weakening any test).

## Context

Measured with a time breakdown added to `out/test/report.md` (`xtask/src/timing.rs`), full
`cargo xtask test qemu` on 2026-12-07, warm caches, nothing else running: **25.0 min**:
QEMU processes 16.6 min (139 runs, one after the other), image building 7.4 min, harness 0.7 min.
The images cost so much because every case group rebuilt the same ramdisk (60 times), wrote a
128 MiB GPT image and a 37 MiB ISO per group to `/mnt/f` (9P to Windows, scanned by Defender;
1.9–13 s per image) although only 2 cases boot an ISO, and many images differed from another
only in `limine.conf`.

## Decision

1. **Images on the WSL disk** (`~/.cache/viceboot/test`, `util::test_dir()`), built once per
   kernel (`TestImages`): the ramdisk once per run; one GPT image per kernel; images that differ
   only in the kernel command line or `resolution:` are `cp --sparse=always --reflink=auto`
   copies of it with `limine.conf` replaced by `mcopy -o` (nothing else on the image differs);
   ISO and MBR images only for the cases that boot one. Only the selected cases' images are
   built (`--only`, `test quick`). An image is deleted once every case booting it passed.
   Serial logs, screenshots and recordings are written there too; `out/test` keeps `report.md`
   and the files of failed cases (copied after the run, detail pointing there).
2. **Parallel runner** (`xtask/src/runner.rs`): every case is prepared as a job first (images
   built, serially), then up to N run at once (`--jobs`, default 3; with `-smp 4` each that is
   12 vCPUs on the 12-thread host), longest first by the durations of the last run. Ports the
   harness picks itself come from an allocator (`runner::port()`). Ports compiled into guest
   programs (net host 47007/47008, sockhost, WiC64 47031–47034, RS232 47034) are named locks:
   two cases holding the same lock never overlap.
3. **Serial cases**: every case that measures a rate, a gap or a timeout in the guest runs
   alone after the parallel part (`SERIAL_CASES` in `xtask/src/main.rs`): `ktest-vice-*` (frame
   rate), `ktest-audio*`, `ktest-time*`, `ktest-apic*`, `ktest-smp*` and `ktest-acpi*` (tick and
   timer rates with ±5–15 % windows), `ktest-net-*` (≥ 100 polls in 200 ms), `ktest-usernet*`,
   `ktest-tcprto*` (TCP timeouts), `ktest-vicemedia*` and `debug-console-{bios,uefi}`
   (recordings), `ktest-rxtest*` (1000 frames/s), `watchdog-*`, `net-failover-*`, and the
   screenshot self-check (needs `boot-uefi-img`'s screenshot).
4. **Tiers**: `cargo xtask test quick` = host tests, `boot-uefi-img`, `boot-bios-usb-mbr`, and the
   cases of the areas a change touches (`--area`, or derived from `git status`; table `AREAS`).
   `cargo xtask test qemu` stays the full suite. Workflow (CLAUDE.md): quick after every
   sub-step, the full suite before a push and at the end of a work block, VirtualBox before an
   owner hardware test.

No case was removed, shortened or given a wider tolerance; the case list of the new runner was
compared with the old one (136 QEMU cases, identical names).

## Alternatives

- **Everything parallel, tolerances as they are**: faster, but load on the host is exactly what
  made `ktest-vice` and `ktest-audio` flaky (PROGRESS Known failures); rejected by the owner's
  rule.
- **Ports passed to the guest on the command line** instead of locks: would let the network
  cases overlap, but they are serial anyway (they measure poll rates) and it would change the
  guest programs; not worth it now.
- **A RAM disk (tmpfs) for images**: the WSL ext4 disk is already fast enough (image copy
  ≈ 0.1–0.8 s); not needed.
- **Keeping per-case images**: 10 GB on F: after a run; deleted after a pass instead (kept for
  failures, for reproducing).

## Consequences

- Result (2026-12-07, same host): 12.6 min instead of 25.0 (preparation 0.9 min, parallel part
  2.8 min, serial part 8.8 min). The serial part dominates now: the timing-sensitive cases.
  Speeding them up would need shorter measurements, which the owner's rule excludes unless the
  result is shown to stay the same.
- A test race that load exposes can now show up in parallel cases: `ktest-hid-bios` failed once
  (a late absolute report from the mouse step counted as the tablet's answer); the test now waits
  for 300 ms without input before each injection marker (`settle()`).
- Logs of passing cases are no longer in `out/test`; they stay in `~/.cache/viceboot/test` until
  the next run.
