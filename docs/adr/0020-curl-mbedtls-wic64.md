# ADR 0020: libcurl + Mbed TLS for VICE's WiC64 emulation

Status: accepted, 2026-12-02 (owner goal "as many of VICE's original features as possible, WiC64
first"; docs/vice-features.md F2/F3).

## Context

VICE compiles its WiC64 user port emulation (`userport_wic64.c`) only with `HAVE_LIBCURL`: HTTP
GET/POST, TCP open/read/write/close and the device's own IP all go through libcurl. Many WiC64
programs use `https://`, so curl needs a TLS backend. VICE turns off the peer check
(`CURLOPT_SSL_VERIFYPEER 0`) but leaves the host-name check on, so no CA bundle is needed, but
the certificate name must still match.

VICEBOOT's userland is musl, statically linked, one thread per process, with no signal delivery.

## Decision

- **curl 8.23.0**, built by xtask (pinned tarball, GPG signature checked like zlib), static, with
  only what WiC64 needs: no threaded resolver (no threads), no IPv6 (VICEBOOT's stack is IPv4), no
  LDAP/SSH/HTTP2/HTTP3/PSL/IDN/brotli/zstd, no CA bundle; zlib from the existing build.
  `curl_disallow_alarm=yes`: without the threaded resolver curl would bound name lookups with
  `alarm()`/SIGALRM (`setitimer`), which VICEBOOT doesn't deliver; musl's resolver timeout
  bounds them instead.
- **Mbed TLS 3.6.8 (LTS)** as curl's TLS backend, built by xtask (pinned by SHA-256; the project
  publishes no signatures), used under its GPL-2.0-or-later option like VICE.
- VICE is configured `--with-libcurl`, with `libcurl_CFLAGS`/`libcurl_LIBS` given directly (no
  pkg-config for the cross build). VICE's own SDL WiC64 menu (`menu_wic64.c`) joins the settings
  UI unchanged.
- The kernel gained what curl needed: `eventfd`/`eventfd2` (curl's wake-up channel; a counter
  descriptor with read, write, poll/select readiness and `O_NONBLOCK`). With one thread per process
  a blocking read of an empty counter could never be woken, so it returns `EAGAIN` like a
  non-blocking one.

## Alternatives

- **OpenSSL** as the TLS backend: larger, and OpenSSL 3 is Apache-2.0 only, which the FSF
  considers incompatible with GPL-2.0-only (VICE). Mbed TLS's GPL option avoids the question.
- **BearSSL / wolfSSL**: BearSSL has had no release since 2018; wolfSSL is larger, and its licence
  would need its own check. Mbed TLS is a common, maintained curl backend.
- **No TLS**: most WiC64 software and the portal use HTTPS; it would be a half feature.
- **Implement timer signals** for curl's alarm: a whole signal-delivery mechanism for one timeout
  that musl already enforces.

## Consequences

- x64sc grows from 3.7 to 5.2 MiB.
- Test: `ktest-wic64-{bios,uefi}`. A hand-assembled C64 program (`xtask/src/wic64test.rs`)
  speaks the WiC64 protocol over the emulated user port: version string, IP (must be the DHCP
  address 10.0.2.15), HTTP GET, HTTPS GET (self-signed certificate for 10.0.2.2), TCP
  open/write/read/close (echo), local time. xtask runs the HTTP and TCP echo servers and
  `openssl s_server` for HTTPS on the host side. The program's exit code names the failing step.
- No Linux reference run for this test: the program checks exact results itself, and the IP it
  expects is QEMU's guest address.
- The build host needs `openssl` (the command) for the HTTPS server and the test certificate.
