# ADR 0030: Locks shared with interrupt handlers turn interrupts off

Status: accepted, 2026-12-06 (the `ktest-storage-uefi` hang, PROGRESS Known failures).

## Context

`ktest-storage-uefi` timed out now and then in full QEMU runs (2026-12-01, then 2 of 4 full runs
on 2026-12-06), never when run alone. The log stopped in the middle of a USB fixture, with no
USB timeout logged.

To see where a hung guest is, `xtask` now asks QEMU, before killing it on a timeout, for each
CPU's registers and the return addresses along the frame-pointer chain (QMP
`human-monitor-command` with `cpu-index`: `info registers`, `x/2gx`), and appends them to the
log. The storage test was rerun with every host core busy and hung on the first try. CPU 0,
resolved with `addr2line`:

```
xhci::Controller::process_events   xhci.rs:308   spin::Mutex::lock (done)
apic::timer_tick                   apic.rs:263   usb::poll
interrupts handler
xhci::Controller::wait             xhci.rs:329   done.lock().remove(..)
xhci::Controller::bulk  <- msc::Transport::command <- ... <- storage.rs:151
```

`wait` held the completion table (`done`, a plain `spin::Mutex`) when the boot CPU's 1 kHz
timer fired. The timer's `usb::poll` → `process_events` had an event to file and waited for the
same lock, with interrupts off: the CPU waited for itself. Host load makes the window (a
timer tick and a completion event both arriving while `done` is held) more likely.

The kernel already had the rule for this (`memory::critical` around `input`'s queues), but the
xHCI driver and the HID handler didn't follow it.

## Decision

1. `kernel::sync::IrqMutex<T>`: a `spin::Mutex` whose guard turns interrupts off on the current
   CPU while it is held, and back on afterwards if they were on before. Same `lock` /
   `try_lock` / `is_locked` interface, so the call sites stay as they are. In a handler,
   interrupts are already off and nothing changes.
2. Every lock that the timer interrupt's `usb::poll` takes with `lock()` is an `IrqMutex`:
   - xHCI `events`, `done` and `slots`;
   - `hid::HIDS`, which `on_report` takes when a keyboard, mouse or pad report arrives.
3. A data structure shared with an interrupt handler uses either an `IrqMutex` (or
   `memory::critical` around the ordinary code's access), or the handler only uses
   `try_lock` and skips the work when the lock is taken.

Tests (`ktest-usb`, BIOS + UEFI):
- `timer_polling_while_the_completion_table_is_held` queues an xHCI No-Op command while it holds
  the completion table for 20 ms (`Controller::noop_while_completions_held`), then waits for
  the No-Op.
  - With the old lock it hangs every time; this was run, and the CPU report showed the same
    `timer_tick` → `process_events` chain.
  - With `IrqMutex` it completes, and it checks that interrupts were off while the table was
    held.
- `irq_mutex_turns_interrupts_off_and_back_on`: the guard's interrupt state, a failed
  `try_lock`, and a lock taken where interrupts were already off.

## What else the timer interrupt locks (checked 2026-12-06)

- `serial::pump`, `audio::poll`, `watchdog::tick` (`STEPS`): `try_lock` in the interrupt.
- Network (`net::tick` → `poll_on`): the stack takes `STACK` with `try_lock`; driver locks are
  taken only under it, except `r8169::poll`, which uses `try_lock` / interrupt-off sections; the
  USB network driver's lock is not taken by a handler.
- `igpu::poll`: no lock.
- `input` (called by HID handlers): `memory::critical` on the ordinary side.

## Alternatives

- **Skip a timer tick when `done` or `slots` is held** (`is_locked` at the start of
  `usb::poll`): it would avoid the deadlock in a few lines, since a lock held by the
  interrupted code is already held when the handler starts. It would not cover `HIDS`, and the
  next lock added to the path would bring the hang back.
- **Wrap each of the ~20 lock sites in `memory::critical`**: same effect as `IrqMutex`, many
  more changed lines, and easy to miss one.
- **Poll USB from a thread instead of the timer interrupt**: no interrupt context at all, but
  the kernel has no threads (M5, not done).

## Consequences

- Code that holds `slots` or `done` delays interrupts on its CPU while it holds them. Those
  sections are short: ring pushes and context writes, never a wait. Every site hands the
  guard back before `command`, `wait` or `control`.
- A hung test now leaves a CPU report in its log.
