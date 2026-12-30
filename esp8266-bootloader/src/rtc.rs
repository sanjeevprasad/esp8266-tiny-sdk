//! Data shared between the bootloader and the application in RTC memory. It
//! survives resets but not power loss.

/// RTC user memory block 64, where rBoot keeps its data.
pub const RTC_ADDRESS: usize = 0x6000_1100 + 64 * 4;

const MAGIC: u32 = 0x2334_ae68;
const CHECKSUM_INIT: u8 = 0xef;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RtcData {
    /// Slot to try once on the next boot.
    pub trial: Option<u8>,
    /// Slot that is running now.
    pub running: u8,
}

const MODE_STANDARD: u8 = 0;
const MODE_TEMP_ROM: u8 = 2;

fn checksum(words: [u32; 2]) -> u8 {
    words
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .fold(CHECKSUM_INIT, |sum, byte| sum ^ byte)
}

impl RtcData {
    pub fn from_words(words: [u32; 3]) -> Option<Self> {
        let [magic, state, check] = words;
        let [stored, _, _, _] = check.to_le_bytes();
        if magic != MAGIC || stored != checksum([magic, state]) {
            return None;
        }
        let [next_mode, _last_mode, running, temp] = state.to_le_bytes();
        let trial = (next_mode & MODE_TEMP_ROM != 0).then_some(temp);
        Some(Self { trial, running })
    }

    pub fn to_words(self) -> [u32; 3] {
        let (next_mode, temp) = match self.trial {
            Some(slot) => (MODE_TEMP_ROM, slot),
            None => (MODE_STANDARD, 0),
        };
        let state = u32::from_le_bytes([next_mode, MODE_STANDARD, self.running, temp]);
        let check = u32::from(checksum([MAGIC, state]));
        [MAGIC, state, check]
    }

    /// Reads the hardware RTC memory. Only meaningful on the ESP8266.
    pub fn read() -> Option<Self> {
        let source = RTC_ADDRESS as *const [u32; 3];
        // SAFETY: RTC user memory, word aligned and always mapped on this chip.
        Self::from_words(unsafe { source.read_volatile() })
    }

    /// Writes the hardware RTC memory. Only meaningful on the ESP8266.
    pub fn write(self) {
        let destination = RTC_ADDRESS as *mut [u32; 3];
        // SAFETY: RTC user memory, word aligned and always mapped on this chip.
        unsafe { destination.write_volatile(self.to_words()) }
    }
}
