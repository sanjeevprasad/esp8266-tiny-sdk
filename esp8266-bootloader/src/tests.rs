use crate::config::Config;
use crate::image::{self, ImageError};
use crate::rtc::RtcData;
use crate::update::{self, UpdateError, Updater};
use crate::{Flash, FlashError, SECTOR_SIZE};

/// 4 MB of NOR flash: erase sets bits, writes can only clear them.
struct Memory(Vec<u8>);

#[derive(Debug)]
enum Error {
    Io,
    Flash,
    Update,
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        println!("{error}");
        Error::Io
    }
}

impl From<FlashError> for Error {
    fn from(_: FlashError) -> Self {
        Error::Flash
    }
}

impl From<UpdateError> for Error {
    fn from(error: UpdateError) -> Self {
        println!("{error:?}");
        Error::Update
    }
}

impl Memory {
    fn new() -> Self {
        Self(vec![0xff; 0x40_0000])
    }

    fn range(&mut self, address: u32, length: usize) -> Result<&mut [u8], FlashError> {
        let start = address as usize;
        self.0.get_mut(start..start + length).ok_or(FlashError)
    }
}

impl Flash for Memory {
    fn read(&mut self, address: u32, words: &mut [u32]) -> Result<(), FlashError> {
        assert_eq!(address % 4, 0);
        let bytes = self.range(address, words.len() * 4)?;
        for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*chunk);
        }
        Ok(())
    }

    fn write(&mut self, address: u32, words: &[u32]) -> Result<(), FlashError> {
        assert_eq!(address % 4, 0);
        let bytes = self.range(address, words.len() * 4)?;
        let source = words.iter().flat_map(|word| word.to_le_bytes());
        bytes
            .iter_mut()
            .zip(source)
            .for_each(|(to, from)| *to &= from);
        Ok(())
    }

    fn erase_sector(&mut self, sector: u32) -> Result<(), FlashError> {
        self.range(sector * SECTOR_SIZE, SECTOR_SIZE as usize)?
            .fill(0xff);
        Ok(())
    }
}

/// An image written by esptool, built from the firmware.
fn firmware() -> std::io::Result<Vec<u8>> {
    let Some(path) = std::env::var_os("RBOOT_TEST_IMAGE") else {
        return Err(std::io::Error::other("RBOOT_TEST_IMAGE is not set"));
    };
    std::fs::read(path)
}

fn put(memory: &mut Memory, address: u32, data: &[u8]) -> Result<(), FlashError> {
    memory.range(address, data.len())?.copy_from_slice(data);
    Ok(())
}

#[test]
fn config_round_trips_and_rejects_blank_flash() -> Result<(), FlashError> {
    let mut memory = Memory::new();
    assert_eq!(Config::load(&mut memory)?, None);
    Config::DEFAULT.store(&mut memory)?;
    assert_eq!(Config::load(&mut memory)?, Some(Config::DEFAULT));
    Ok(())
}

#[test]
fn rtc_data_round_trips_and_rejects_garbage() {
    let data = RtcData {
        trial: Some(1),
        running: 0,
    };
    assert_eq!(RtcData::from_words(data.to_words()), Some(data));
    assert_eq!(RtcData::from_words([0; 3]), None);
    let [magic, state, check] = data.to_words();
    assert_eq!(RtcData::from_words([magic, state ^ 1 << 16, check]), None);
}

#[test]
#[ignore = "needs a firmware image; run test.sh"]
fn verifies_a_real_image_and_detects_damage() -> Result<(), Error> {
    let data = firmware()?;
    let mut memory = Memory::new();
    put(&mut memory, 0x2000, &data)?;
    assert!(image::verify(&mut memory, 0x2000).is_ok());

    // One flipped bit in the flash code, which only the CRC covers.
    memory
        .range(0x2000 + 100, 1)?
        .iter_mut()
        .for_each(|b| *b ^= 1);
    assert_eq!(image::verify(&mut memory, 0x2000), Err(ImageError::Crc));
    assert_eq!(
        image::verify(&mut memory, 0x20_2000),
        Err(ImageError::Header)
    );
    Ok(())
}

#[test]
#[ignore = "needs a firmware image; run test.sh"]
fn update_trial_confirm_and_fallback() -> Result<(), Error> {
    let data = firmware()?;
    let mut memory = Memory::new();
    let config = Config::DEFAULT;
    config.store(&mut memory)?;
    put(&mut memory, 0x2000, &data)?;

    // Download into slot 1 in odd sized pieces. `finish` writes RTC memory,
    // which a PC does not have, so verify the result directly.
    let mut updater = Updater::new(&mut memory, 0)?;
    assert_eq!(updater.slot(), 1);
    for piece in data.chunks(1021) {
        updater.write(&mut memory, piece)?;
    }
    updater.write(&mut memory, &[0xff; 256])?;
    assert!(image::verify(&mut memory, 0x20_2000).is_ok());

    let trial = update::choose(&mut memory, &config, Some(1));
    assert_eq!(trial.map(|c| c.slot), Some(1));
    // No confirmation: the next boot returns to slot 0.
    let next = update::choose(&mut memory, &config, None);
    assert_eq!(next.map(|c| c.slot), Some(0));

    assert!(update::is_trial(&mut memory, 1)?);
    assert_eq!(
        Updater::new(&mut memory, 1).err(),
        Some(UpdateError::NotConfirmed)
    );
    update::confirm(&mut memory, 1)?;
    let Some(confirmed) = Config::load(&mut memory)? else {
        return Err(UpdateError::NoConfig.into());
    };
    assert_eq!(confirmed.current, 1);

    // A damaged current slot falls back to the other one.
    memory.erase_sector(0x20_2000 / SECTOR_SIZE)?;
    let fallback = update::choose(&mut memory, &confirmed, None);
    assert_eq!(fallback.map(|c| c.slot), Some(0));
    Ok(())
}
