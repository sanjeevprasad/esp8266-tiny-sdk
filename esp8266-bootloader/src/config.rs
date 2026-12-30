//! The boot config in flash sector 1.

use crate::{Flash, FlashError, SECTOR_SIZE};

pub const CONFIG_ADDRESS: u32 = SECTOR_SIZE;
pub const MAX_SLOTS: usize = 4;
/// A slot must stay inside one 1 MB window, which is what the chip can map.
pub const SLOT_SIZE: u32 = 0x10_0000 - 0x2000;

const MAGIC: u8 = 0xe1;
const VERSION: u8 = 0x01;
const WORDS: usize = 2 + MAX_SLOTS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Slot used for normal boots.
    pub current: u8,
    pub count: u8,
    pub slots: [u32; MAX_SLOTS],
}

impl Config {
    /// Two slots for 4 MB flash.
    pub const DEFAULT: Self = Self {
        current: 0,
        count: 2,
        slots: [0x00_2000, 0x20_2000, 0, 0],
    };

    pub fn slot_address(&self, slot: u8) -> Option<u32> {
        if slot >= self.count {
            return None;
        }
        self.slots.get(usize::from(slot)).copied()
    }

    /// `None` if the sector does not hold a usable config.
    pub fn load(flash: &mut impl Flash) -> Result<Option<Self>, FlashError> {
        let mut words = [0; WORDS];
        flash.read(CONFIG_ADDRESS, &mut words)?;
        let [head, tail, slots @ ..] = words;

        let [magic, version, _mode, current] = head.to_le_bytes();
        let [_gpio_slot, count, _, _] = tail.to_le_bytes();
        if magic != MAGIC || version != VERSION {
            return Ok(None);
        }
        if count == 0 || usize::from(count) > MAX_SLOTS || current >= count {
            return Ok(None);
        }
        Ok(Some(Self {
            current,
            count,
            slots,
        }))
    }

    pub fn store(&self, flash: &mut impl Flash) -> Result<(), FlashError> {
        let [a, b, c, d] = self.slots;
        let head = u32::from_le_bytes([MAGIC, VERSION, 0, self.current]);
        let tail = u32::from_le_bytes([0, self.count, 0, 0]);

        flash.erase_sector(CONFIG_ADDRESS / SECTOR_SIZE)?;
        flash.write(CONFIG_ADDRESS, &[head, tail, a, b, c, d])
    }
}
