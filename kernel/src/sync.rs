//! A spin lock for data that interrupt handlers share with ordinary code.
//!
//! With a plain `spin::Mutex`, a CPU that holds the lock and takes an
//! interrupt whose handler wants the same lock spins forever: the handler
//! waits for code that can't run until the handler returns. `IrqMutex` turns
//! interrupts off on the current CPU while it is held (the rule
//! `memory::critical` follows for `input`). In a handler interrupts are
//! already off, so it changes nothing there.
//!
//! Found 2026-12-06: `ktest-storage-uefi` hung on the boot CPU, `xhci::wait`
//! holding the completion table when the 1 kHz timer's `usb::poll` wanted it.

use core::ops::{Deref, DerefMut};

use x86_64::instructions::interrupts;

pub struct IrqMutex<T> {
    inner: spin::Mutex<T>,
}

/// Holds the lock; interrupts are on again after it is dropped if they were
/// on before. Drop guards in reverse order of taking them (normal scoping):
/// dropping an outer guard first turns interrupts back on early.
pub struct IrqGuard<'a, T> {
    guard: Option<spin::MutexGuard<'a, T>>,
    were_on: bool,
}

impl<T> IrqMutex<T> {
    pub const fn new(value: T) -> Self {
        IrqMutex { inner: spin::Mutex::new(value) }
    }

    pub fn lock(&self) -> IrqGuard<'_, T> {
        let were_on = interrupts::are_enabled();
        interrupts::disable();
        IrqGuard { guard: Some(self.inner.lock()), were_on }
    }

    pub fn try_lock(&self) -> Option<IrqGuard<'_, T>> {
        let were_on = interrupts::are_enabled();
        interrupts::disable();
        match self.inner.try_lock() {
            Some(g) => Some(IrqGuard { guard: Some(g), were_on }),
            None => {
                if were_on {
                    interrupts::enable();
                }
                None
            }
        }
    }

    pub fn is_locked(&self) -> bool {
        self.inner.is_locked()
    }
}

impl<T> Deref for IrqGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.guard.as_ref().unwrap()
    }
}

impl<T> DerefMut for IrqGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.guard.as_mut().unwrap()
    }
}

impl<T> Drop for IrqGuard<'_, T> {
    fn drop(&mut self) {
        // Unlock first, then let interrupts in.
        drop(self.guard.take());
        if self.were_on {
            interrupts::enable();
        }
    }
}
