/* The futex constants libc++ (atomic.cpp) needs, as defined by the Linux x86-64
 * system-call ABI. VICEBOOT's own minimal header (Phase 8c, ADR 0017): musl
 * ships no kernel headers, and only these values are used. */
#ifndef VICEBOOT_LINUX_FUTEX_H
#define VICEBOOT_LINUX_FUTEX_H

#define FUTEX_WAIT 0
#define FUTEX_WAKE 1
#define FUTEX_PRIVATE_FLAG 128
#define FUTEX_WAIT_PRIVATE (FUTEX_WAIT | FUTEX_PRIVATE_FLAG)
#define FUTEX_WAKE_PRIVATE (FUTEX_WAKE | FUTEX_PRIVATE_FLAG)

#endif
