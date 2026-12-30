//! A Rust port of the parts of rBoot this project uses, shared by the
//! bootloader and the application. The config sector and RTC data layouts are
//! the same as rBoot's. See `LICENSE`.

#![cfg_attr(not(test), no_std)]

pub mod config;
pub mod image;
pub mod rtc;
pub mod update;

#[cfg(test)]
mod tests;

pub const SECTOR_SIZE: u32 = 0x1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashError;

/// Word-aligned access to the SPI flash.
pub trait Flash {
    fn read(&mut self, address: u32, words: &mut [u32]) -> Result<(), FlashError>;
    fn write(&mut self, address: u32, words: &[u32]) -> Result<(), FlashError>;
    fn erase_sector(&mut self, sector: u32) -> Result<(), FlashError>;
}
