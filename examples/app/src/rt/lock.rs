//! `critical-section`: raise the interrupt level, then restore it. Nests.

use core::arch::asm;

struct InterruptLock;
critical_section::set_impl!(InterruptLock);

// SAFETY: with one core, masking interrupts excludes all other code. The NMI is
// not masked, and nothing of ours runs from it.
unsafe impl critical_section::Impl for InterruptLock {
    unsafe fn acquire() -> critical_section::RawRestoreState {
        let previous: u32;
        // SAFETY: reads PS and sets the interrupt level to 15.
        unsafe { asm!("rsil {0}, 15", out(reg) previous) };
        previous
    }

    unsafe fn release(previous: critical_section::RawRestoreState) {
        // SAFETY: restores the PS value `acquire` returned.
        unsafe { asm!("wsr.ps {0}", "rsync", in(reg) previous) };
    }
}
