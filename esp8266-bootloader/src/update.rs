//! Slot selection for the bootloader, and updates from the application.

use crate::config::{Config, SLOT_SIZE};
use crate::image::{self, Image, ImageError};
use crate::rtc::RtcData;
use crate::{Flash, FlashError, SECTOR_SIZE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub slot: u8,
    pub image: Image,
}

fn check(flash: &mut impl Flash, config: &Config, slot: u8) -> Option<Image> {
    let address = config.slot_address(slot)?;
    image::verify(flash, address).ok()
}

/// Picks the slot to boot: the trial slot if one is requested and good, else the
/// current one, else the nearest good slot before it.
pub fn choose(flash: &mut impl Flash, config: &Config, trial: Option<u8>) -> Option<Choice> {
    if let Some(slot) = trial
        && let Some(image) = check(flash, config, slot)
    {
        return Some(Choice { slot, image });
    }

    let mut slot = config.current;
    for _ in 0..config.count {
        if let Some(image) = check(flash, config, slot) {
            return Some(Choice { slot, image });
        }
        slot = match slot.checked_sub(1) {
            Some(previous) => previous,
            None => config.count - 1,
        };
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateError {
    Flash,
    NoConfig,
    /// The running firmware is on trial, so the other slot is the only fallback.
    NotConfirmed,
    TooLarge,
    Image(ImageError),
}

impl From<FlashError> for UpdateError {
    fn from(_: FlashError) -> Self {
        UpdateError::Flash
    }
}

fn load_config(flash: &mut impl Flash) -> Result<Config, UpdateError> {
    match Config::load(flash)? {
        Some(config) => Ok(config),
        None => Err(UpdateError::NoConfig),
    }
}

/// True if `running` has been booted on trial and not yet confirmed.
pub fn is_trial(flash: &mut impl Flash, running: u8) -> Result<bool, UpdateError> {
    Ok(load_config(flash)?.current != running)
}

/// Makes the running slot the one used from now on. Call once the new firmware
/// has shown that it works.
pub fn confirm(flash: &mut impl Flash, running: u8) -> Result<(), UpdateError> {
    let mut config = load_config(flash)?;
    if config.current == running {
        return Ok(());
    }
    if config.slot_address(running).is_none() {
        return Err(UpdateError::NoConfig);
    }
    config.current = running;
    config.store(flash)?;
    Ok(())
}

const BUFFER_WORDS: usize = 64;
const BUFFER_BYTES: usize = BUFFER_WORDS * 4;

/// Writes a new image into the slot that is not running. Feed it the downloaded
/// bytes in order, then call [`Updater::finish`].
///
/// The CRC only detects damage. Check a signature before trusting an image that
/// came over a network.
pub struct Updater {
    slot: u8,
    start: u32,
    written: u32,
    buffer: [u8; BUFFER_BYTES],
    filled: usize,
}

impl Updater {
    pub fn new(flash: &mut impl Flash, running: u8) -> Result<Self, UpdateError> {
        let config = load_config(flash)?;
        if config.current != running {
            return Err(UpdateError::NotConfirmed);
        }
        let slot = (running + 1) % config.count;
        let Some(start) = config.slot_address(slot) else {
            return Err(UpdateError::NoConfig);
        };
        if slot == running {
            return Err(UpdateError::NoConfig);
        }
        Ok(Self {
            slot,
            start,
            written: 0,
            buffer: [0xff; BUFFER_BYTES],
            filled: 0,
        })
    }

    pub fn write(&mut self, flash: &mut impl Flash, data: &[u8]) -> Result<(), UpdateError> {
        for byte in data {
            let Some(target) = self.buffer.get_mut(self.filled) else {
                return Err(UpdateError::Flash);
            };
            *target = *byte;
            self.filled += 1;
            if self.filled == BUFFER_BYTES {
                self.flush(flash)?;
            }
        }
        Ok(())
    }

    fn flush(&mut self, flash: &mut impl Flash) -> Result<(), UpdateError> {
        if self.filled == 0 {
            return Ok(());
        }
        if self.written + BUFFER_BYTES as u32 > SLOT_SIZE {
            return Err(UpdateError::TooLarge);
        }
        let address = self.start + self.written;
        if address.is_multiple_of(SECTOR_SIZE) {
            flash.erase_sector(address / SECTOR_SIZE)?;
        }
        let mut words = [0; BUFFER_WORDS];
        for (word, bytes) in words.iter_mut().zip(self.buffer.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        flash.write(address, &words)?;
        self.written += BUFFER_BYTES as u32;
        self.buffer = [0xff; BUFFER_BYTES];
        self.filled = 0;
        Ok(())
    }

    /// Verifies what was written and asks the bootloader to try it once.
    /// Restart afterwards. Returns the slot number.
    pub fn finish(mut self, flash: &mut impl Flash, running: u8) -> Result<u8, UpdateError> {
        self.flush(flash)?;
        image::verify(flash, self.start).map_err(UpdateError::Image)?;
        RtcData {
            trial: Some(self.slot),
            running,
        }
        .write();
        Ok(self.slot)
    }

    pub fn slot(&self) -> u8 {
        self.slot
    }
}
