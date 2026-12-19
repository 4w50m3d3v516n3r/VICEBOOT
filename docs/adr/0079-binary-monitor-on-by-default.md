# ADR 0079: the binary monitor stays on by default (owner, Q6)

Status: accepted, 2026-12-19 (owner, to Q6: "Leave it turned on.")

## Context

SPEC §6 wants a "Developer mode" switch for VICE's binary monitor on the network (TCP port 6502),
**off** by default, restricted to the local subnet, with its risk documented: the monitor has no
password. Anyone who reaches the port can read and change the C64's memory, start programs and
write files on the VICEBOOT stick.

Since ADR 0019 the monitor has been **on** by default (overlay `ui.c`), so that `cargo c64 run
--target` (ADR 0044) and the acceptance projects (ADR 0075) reach a fresh stick at once. The menu
can switch it off (F12 → Network → *Binary monitor*), and that is saved. This was question Q6.

## Decision

The owner decided on 2026-12-19: leave it on. Nothing in the code changes.

## Alternatives

- **Off by default, as the SPEC says.** Safer in shared networks. But each user would have to find
  the switch once before `cargo c64 run --target` works, and the error a developer sees then
  ("connection refused") doesn't say why.
- **On, but only for the local subnet.** Not built: the network stack has no such filter today.
  Most home networks keep the port from the internet anyway (the router's NAT), but not from other
  devices in the same network.

## Consequences

- Both READMEs (and so the stick's README.txt and LIESMICH.txt) say that the monitor is on, has no
  password, and where to switch it off. This is the "document the risk" part of the SPEC.
- The deviation from SPEC §6 stays visible here. The subnet filter is still open work, should the
  owner want it later.
