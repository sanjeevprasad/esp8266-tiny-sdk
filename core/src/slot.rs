//! The application's side of the bootloader: flash access, and confirming or
//! rolling back firmware that is on trial.

use esp8266_bootloader::config::Config;
use esp8266_bootloader::rtc::RtcData;
use esp8266_bootloader::{Flash, FlashError, update};
use esp8266_sys as sys;

/// How long new firmware has to prove itself before rolling back.
const TRIAL_SECONDS: u32 = 60;

pub struct SdkFlash;

fn status(code: u32) -> Result<(), FlashError> {
    if code != 0 {
        return Err(FlashError);
    }
    Ok(())
}

impl Flash for SdkFlash {
    fn read(&mut self, address: u32, words: &mut [u32]) -> Result<(), FlashError> {
        let bytes = size_of_val(words) as u32;
        // SAFETY: `words` is aligned and writable for `bytes` bytes.
        status(unsafe { sys::spi_flash_read(address, words.as_mut_ptr(), bytes) })
    }

    fn write(&mut self, address: u32, words: &[u32]) -> Result<(), FlashError> {
        let bytes = size_of_val(words) as u32;
        // SAFETY: `words` is aligned and readable for `bytes` bytes.
        status(unsafe { sys::spi_flash_write(address, words.as_ptr(), bytes) })
    }

    fn erase_sector(&mut self, sector: u32) -> Result<(), FlashError> {
        let Ok(sector) = u16::try_from(sector) else {
            return Err(FlashError);
        };
        status(sys::spi_flash_erase_sector(sector))
    }
}

/// The slot the bootloader started.
fn running() -> Option<u8> {
    RtcData::read().map(|data| data.running)
}

pub fn report() {
    let Some(slot) = running() else {
        println!("slot unknown: not started by our bootloader");
        return;
    };
    let current = Config::load(&mut SdkFlash).ok().flatten();
    let on_trial = current.is_some_and(|config| config.current != slot);
    let note = if on_trial { ", on trial" } else { "" };
    println!("running slot {slot}{note}");
}

pub struct Trial {
    seconds: u32,
    settled: bool,
}

impl Trial {
    pub const fn new() -> Self {
        Self {
            seconds: 0,
            settled: false,
        }
    }

    /// Call once a second. Confirms trial firmware when `healthy`, and restarts
    /// into the previous firmware if that takes too long.
    pub fn tick(&mut self, healthy: bool) {
        if self.settled {
            return;
        }
        let Some(slot) = running() else {
            self.settled = true;
            return;
        };
        if !matches!(update::is_trial(&mut SdkFlash, slot), Ok(true)) {
            self.settled = true;
            return;
        }
        if healthy {
            self.confirm(slot);
            return;
        }
        self.seconds += 1;
        if self.seconds < TRIAL_SECONDS {
            return;
        }
        println!("new firmware did not become healthy, rolling back");
        sys::system_restart();
    }

    fn confirm(&mut self, slot: u8) {
        if update::confirm(&mut SdkFlash, slot).is_err() {
            println!("could not confirm slot {slot}, will retry");
            return;
        }
        println!("slot {slot} confirmed");
        self.settled = true;
    }
}
