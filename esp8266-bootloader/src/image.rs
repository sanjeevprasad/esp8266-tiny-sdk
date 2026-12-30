//! Checks an application image in the "version 2" format that
//! `esptool elf2image --version 2` writes:
//!
//! ```text
//! EA 04 mode size entry | 0 irom_len | flash code
//! E9 count mode size entry | (address length data)* | padding, XOR byte
//! CRC32 of everything above
//! ```

use crate::config::SLOT_SIZE;
use crate::{Flash, FlashError};

const IMAGE_MAGIC: [u8; 2] = [0xea, 0x04];
const RAM_MAGIC: u8 = 0xe9;
const CHECKSUM_INIT: u8 = 0xef;
const MAX_SEGMENTS: u8 = 16;
const CHUNK_WORDS: usize = 64;
const CHUNK_BYTES: u32 = CHUNK_WORDS as u32 * 4;

const IRAM: core::ops::Range<u32> = 0x4010_0000..0x4010_8000;
const DRAM: core::ops::Range<u32> = 0x3ffe_8000..0x3fff_c000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageError {
    Flash,
    Header,
    Segment,
    Checksum,
    Crc,
}

impl From<FlashError> for ImageError {
    fn from(_: FlashError) -> Self {
        ImageError::Flash
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Image {
    /// Flash address of the header that lists the RAM segments.
    pub ram_header: u32,
}

fn read_pair(flash: &mut impl Flash, address: u32) -> Result<[u32; 2], FlashError> {
    let mut words = [0; 2];
    flash.read(address, &mut words)?;
    Ok(words)
}

fn fits(range: &core::ops::Range<u32>, start: u32, length: u32) -> bool {
    start >= range.start && start <= range.end && length <= range.end - start
}

/// Calls `visit` with the contents of `address..address + length`.
fn for_each_word(
    flash: &mut impl Flash,
    mut address: u32,
    mut length: u32,
    mut visit: impl FnMut(u32),
) -> Result<(), FlashError> {
    let mut chunk = [0; CHUNK_WORDS];
    while length > 0 {
        let bytes = length.min(CHUNK_BYTES);
        let Some(words) = chunk.get_mut(..(bytes / 4) as usize) else {
            return Err(FlashError);
        };
        flash.read(address, words)?;
        words.iter().for_each(|word| visit(*word));
        address += bytes;
        length -= bytes;
    }
    Ok(())
}

/// The CRC32 used for ESP8266 images: IEEE CRC32, then adjusted.
struct Crc(u32);

const CRC_TABLE: [u32; 16] = [
    0x0000_0000,
    0x1db7_1064,
    0x3b6e_20c8,
    0x26d9_30ac,
    0x76dc_4190,
    0x6b6b_51f4,
    0x4db2_6158,
    0x5005_713c,
    0xedb8_8320,
    0xf00f_9344,
    0xd6d6_a3e8,
    0xcb61_b38c,
    0x9b64_c2b0,
    0x86d3_d2d4,
    0xa00a_e278,
    0xbdbd_f21c,
];

impl Crc {
    fn update(&mut self, word: u32) {
        self.0 ^= word;
        for _ in 0..8 {
            let entry = CRC_TABLE.get((self.0 & 0xf) as usize);
            let Some(entry) = entry else {
                return;
            };
            self.0 = (self.0 >> 4) ^ entry;
        }
    }

    fn finish(self) -> u32 {
        let crc = !self.0;
        if crc & 0x8000_0000 != 0 {
            return !crc;
        }
        crc + 1
    }
}

/// Checks the headers, segment addresses, XOR byte and CRC of the image at
/// `base`. Nothing is loaded.
pub fn verify(flash: &mut impl Flash, base: u32) -> Result<Image, ImageError> {
    let mut header = [0; 4];
    flash.read(base, &mut header)?;
    let [first, _entry, irom_address, irom_length] = header;
    let [magic, version, _, _] = first.to_le_bytes();
    if [magic, version] != IMAGE_MAGIC || irom_address != 0 {
        return Err(ImageError::Header);
    }
    if irom_length % 16 != 0 || irom_length >= SLOT_SIZE {
        return Err(ImageError::Header);
    }

    let end = base + SLOT_SIZE;
    let ram_header = base + 16 + irom_length;
    let [second, entry] = read_pair(flash, ram_header)?;
    let [magic, count, _, _] = second.to_le_bytes();
    if magic != RAM_MAGIC || count == 0 || count > MAX_SEGMENTS || !IRAM.contains(&entry) {
        return Err(ImageError::Header);
    }

    let mut position = ram_header + 8;
    let mut sum = CHECKSUM_INIT;
    for _ in 0..count {
        let [address, length] = read_pair(flash, position)?;
        position += 8;
        let in_ram = fits(&IRAM, address, length) || fits(&DRAM, address, length);
        if !in_ram || length % 4 != 0 || position >= end || length > end - position {
            return Err(ImageError::Segment);
        }
        for_each_word(flash, position, length, |word| {
            sum = word.to_le_bytes().iter().fold(sum, |sum, byte| sum ^ byte);
        })?;
        position += length;
    }

    // The XOR byte is the last byte of the next 16 byte block.
    let covered = (position | 0xf) + 1;
    let mut last = [0];
    flash.read(covered - 4, &mut last)?;
    let [word] = last;
    let [_, _, _, stored] = word.to_le_bytes();
    if stored != sum {
        return Err(ImageError::Checksum);
    }

    let mut crc = Crc(!0);
    for_each_word(flash, base, covered - base, |word| crc.update(word))?;
    let mut stored = [0];
    flash.read(covered, &mut stored)?;
    if stored != [crc.finish()] {
        return Err(ImageError::Crc);
    }

    Ok(Image { ram_header })
}
