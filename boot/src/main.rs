//! Second-stage bootloader, a Rust port of rBoot's design (see ../esp8266-bootloader/LICENSE).
//!
//! The chip's ROM loads this from flash offset 0. It picks a slot, verifies the
//! image, loads its RAM segments and jumps to it.

#![no_std]
#![no_main]

use core::mem::transmute;

use esp8266_bootloader::config::Config;
use esp8266_bootloader::rtc::RtcData;
use esp8266_bootloader::{Flash, FlashError, update};

/// Free for the second stage: the application only uses the first 32 KB of IRAM.
const STAGE2_ADDRESS: usize = 0x4010_fc00;

unsafe extern "C" {
    fn SPIRead(address: u32, destination: *mut u32, bytes: u32) -> u32;
    fn SPIWrite(address: u32, source: *const u32, bytes: u32) -> u32;
    safe fn SPIEraseSector(sector: u32) -> u32;
    safe fn uart_tx_one_char(byte: u8) -> u32;

    static _stage2_start: u32;
    static _stage2_end: u32;
}

struct RomFlash;

fn status(code: u32) -> Result<(), FlashError> {
    if code != 0 {
        return Err(FlashError);
    }
    Ok(())
}

impl Flash for RomFlash {
    fn read(&mut self, address: u32, words: &mut [u32]) -> Result<(), FlashError> {
        let bytes = size_of_val(words) as u32;
        // SAFETY: `words` is aligned and writable for `bytes` bytes.
        status(unsafe { SPIRead(address, words.as_mut_ptr(), bytes) })
    }

    fn write(&mut self, address: u32, words: &[u32]) -> Result<(), FlashError> {
        let bytes = size_of_val(words) as u32;
        // SAFETY: `words` is aligned and readable for `bytes` bytes.
        status(unsafe { SPIWrite(address, words.as_ptr(), bytes) })
    }

    fn erase_sector(&mut self, sector: u32) -> Result<(), FlashError> {
        status(SPIEraseSector(sector))
    }
}

/// Printed at the ROM's own baud rate, 74880 with a 26 MHz crystal.
fn print(text: &str) {
    for byte in text.bytes() {
        uart_tx_one_char(byte);
    }
}

/// Returns the flash address of the chosen image's RAM header.
#[inline(never)]
fn select() -> Option<u32> {
    let mut flash = RomFlash;
    print("\r\nboot: ");

    let config = match Config::load(&mut flash) {
        Ok(Some(config)) => config,
        Ok(None) => {
            print("new config, ");
            if Config::DEFAULT.store(&mut flash).is_err() {
                print("cannot save it, ");
            }
            Config::DEFAULT
        }
        Err(FlashError) => {
            print("flash read failed\r\n");
            return None;
        }
    };

    // A trial is used up here, so a crash returns to the current slot.
    let trial = RtcData::read().and_then(|data| data.trial);
    RtcData {
        trial: None,
        running: config.current,
    }
    .write();

    let Some(choice) = update::choose(&mut flash, &config, trial) else {
        print("no good image\r\n");
        return None;
    };

    let on_trial = trial == Some(choice.slot);
    if !on_trial && choice.slot != config.current {
        print("current slot is bad, ");
        let repaired = Config {
            current: choice.slot,
            ..config
        };
        if repaired.store(&mut flash).is_err() {
            print("cannot save config, ");
        }
    }
    RtcData {
        trial: None,
        running: choice.slot,
    }
    .write();

    print(if on_trial { "trial of slot " } else { "slot " });
    uart_tx_one_char(b'0' + choice.slot);
    print("\r\n");
    Some(choice.image.ram_header)
}

/// Loads the RAM segments and starts the application.
///
/// Runs from a copy at [`STAGE2_ADDRESS`], so it must only call ROM functions
/// and must not use constants in RAM: both are overwritten as it loads.
/// `build.sh` checks that its literals point nowhere else.
#[unsafe(link_section = ".stage2.text")]
#[inline(never)]
unsafe extern "C" fn stage2(ram_header: u32) -> ! {
    let mut header = [0u32; 2];
    // SAFETY: the image was verified, so every segment lies in RAM that this
    // code and the stack do not occupy.
    unsafe {
        SPIRead(ram_header, header.as_mut_ptr(), 8);
        let [first, entry] = header;
        let mut remaining = (first >> 8) & 0xff;
        let mut position = ram_header.wrapping_add(8);

        while remaining != 0 {
            let mut segment = [0u32; 2];
            SPIRead(position, segment.as_mut_ptr(), 8);
            let [mut address, mut length] = segment;
            position = position.wrapping_add(8);

            while length != 0 {
                let bytes = if length < 0x1000 { length } else { 0x1000 };
                SPIRead(position, address as *mut u32, bytes);
                position = position.wrapping_add(bytes);
                address = address.wrapping_add(bytes);
                length = length.wrapping_sub(bytes);
            }
            remaining = remaining.wrapping_sub(1);
        }

        let start: extern "C" fn() = transmute(entry as usize);
        start();
    }
    loop {
        core::hint::spin_loop();
    }
}

/// Entry point. Returning hands control back to the ROM.
#[unsafe(no_mangle)]
pub extern "C" fn call_user_start() {
    let Some(ram_header) = select() else {
        return;
    };

    let start = &raw const _stage2_start;
    let end = &raw const _stage2_end;
    let words = (end as usize - start as usize) / 4;
    for index in 0..words {
        // SAFETY: copies the stage2 section into unused IRAM, word by word.
        unsafe {
            let word = start.add(index).read_volatile();
            (STAGE2_ADDRESS as *mut u32).add(index).write_volatile(word);
        }
    }

    let offset = stage2 as *const () as usize - start as usize;
    // SAFETY: the same function, at the same offset in the copied section.
    unsafe {
        let copy: unsafe extern "C" fn(u32) -> ! = transmute(STAGE2_ADDRESS + offset);
        copy(ram_header)
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
