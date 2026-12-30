//! Lets code run from either slot of a 4 MB flash.
//!
//! The chip maps one 1 MB window of flash into the address space. The SDK picks
//! the first one; this picks the window holding the running slot. Every slot is
//! at the same offset in its window, so one image works in all of them.
//! A port of rBoot's `rboot-bigflash.c` (see `esp8266-bootloader/LICENSE`).

use core::cell::UnsafeCell;

use esp8266_bootloader::config::CONFIG_ADDRESS;
use esp8266_bootloader::rtc::RTC_ADDRESS;

unsafe extern "C" {
    fn SPIRead(address: u32, destination: *mut u32, bytes: u32) -> u32;
    fn __real_Cache_Read_Enable(odd: u32, bank: u32, size: u32);
}

struct Window(UnsafeCell<u32>);
// SAFETY: written on the first call during startup, before anything else runs.
unsafe impl Sync for Window {}

/// Not zero, so that it is loaded with the image and not cleared later.
static WINDOW: Window = Window(UnsafeCell::new(u32::MAX));

/// Replaces `Cache_Read_Enable` through the linker's `--wrap`. It runs while
/// flash is not mapped, so it must be in IRAM and call nothing in flash.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".iram.text")]
pub unsafe extern "C" fn __wrap_Cache_Read_Enable(_odd: u32, _bank: u32, size: u32) {
    // SAFETY: see `Window`. The registers and config sector are always readable,
    // and the bootloader has filled in the RTC data before starting us.
    unsafe {
        let mut window = WINDOW.0.get().read_volatile();
        if window == u32::MAX {
            let state = ((RTC_ADDRESS + 4) as *const u32).read_volatile();
            let slot = (state >> 16) & 0b11;
            let mut address = 0;
            SPIRead(CONFIG_ADDRESS + 8 + slot * 4, &mut address, 4);
            window = address >> 20;
            WINDOW.0.get().write_volatile(window);
        }
        __real_Cache_Read_Enable(window & 1, window >> 1, size);
    }
}
