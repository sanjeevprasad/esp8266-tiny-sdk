//! All usable pins: GPIO0-5 and GPIO12-16. GPIO6-11 are wired to the flash chip.

const GPIO_BASE: usize = 0x6000_0300;
const GPIO_OUT_SET: usize = GPIO_BASE + 0x04;
const GPIO_OUT_CLEAR: usize = GPIO_BASE + 0x08;
const GPIO_ENABLE_SET: usize = GPIO_BASE + 0x10;
const GPIO_ENABLE_CLEAR: usize = GPIO_BASE + 0x14;
const GPIO_IN: usize = GPIO_BASE + 0x18;

const IO_MUX_BASE: usize = 0x6000_0800;
const IO_MUX_FUNCTION_MASK: u32 = 0x13 << 4;
const IO_MUX_PULLUP: u32 = 1 << 7;

// GPIO16 lives in the RTC block and has its own registers.
const RTC_GPIO_OUT: usize = 0x6000_0768;
const RTC_GPIO_ENABLE: usize = 0x6000_0774;
const RTC_GPIO_IN: usize = 0x6000_078C;
const RTC_GPIO_CONF: usize = 0x6000_0790;
const PAD_XPD_DCDC_CONF: usize = 0x6000_07A0;

#[derive(Clone, Copy)]
pub enum Pin {
    Gpio0 = 0,
    Gpio1 = 1,
    Gpio2 = 2,
    Gpio3 = 3,
    Gpio4 = 4,
    Gpio5 = 5,
    Gpio12 = 12,
    Gpio13 = 13,
    Gpio14 = 14,
    Gpio15 = 15,
    Gpio16 = 16,
}

/// Every pin that can be used.
pub const ALL: [Pin; 11] = [
    Pin::Gpio0,
    Pin::Gpio1,
    Pin::Gpio2,
    Pin::Gpio3,
    Pin::Gpio4,
    Pin::Gpio5,
    Pin::Gpio12,
    Pin::Gpio13,
    Pin::Gpio14,
    Pin::Gpio15,
    Pin::Gpio16,
];

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Input,
    InputPullUp,
    Output,
}

/// GPIO16 has no internal pull-up.
pub struct NoPullUp;

fn read(register: usize) -> u32 {
    // SAFETY: only called with the peripheral register addresses above.
    unsafe { (register as *const u32).read_volatile() }
}

fn write(register: usize, value: u32) {
    // SAFETY: only called with the peripheral register addresses above.
    unsafe { (register as *mut u32).write_volatile(value) }
}

fn modify(register: usize, clear: u32, set: u32) {
    write(register, (read(register) & !clear) | set);
}

impl Pin {
    pub fn number(self) -> u8 {
        self as u8
    }

    /// IO mux register and the function number that selects GPIO.
    fn mux(self) -> Option<(usize, u32)> {
        let (offset, function) = match self {
            Pin::Gpio0 => (0x34, 0),
            Pin::Gpio1 => (0x18, 3),
            Pin::Gpio2 => (0x38, 0),
            Pin::Gpio3 => (0x14, 3),
            Pin::Gpio4 => (0x3C, 0),
            Pin::Gpio5 => (0x40, 0),
            Pin::Gpio12 => (0x04, 3),
            Pin::Gpio13 => (0x08, 3),
            Pin::Gpio14 => (0x0C, 3),
            Pin::Gpio15 => (0x10, 3),
            Pin::Gpio16 => return None,
        };
        Some((IO_MUX_BASE + offset, function))
    }

    pub fn set_mode(self, mode: Mode) -> Result<(), NoPullUp> {
        let Some((register, function)) = self.mux() else {
            return set_gpio16_mode(mode);
        };
        let select = (((function & 0b100) << 2) | (function & 0b11)) << 4;
        let pull_up = if mode == Mode::InputPullUp {
            IO_MUX_PULLUP
        } else {
            0
        };
        modify(
            register,
            IO_MUX_FUNCTION_MASK | IO_MUX_PULLUP,
            select | pull_up,
        );

        let direction = if mode == Mode::Output {
            GPIO_ENABLE_SET
        } else {
            GPIO_ENABLE_CLEAR
        };
        write(direction, 1 << self.number());
        Ok(())
    }

    pub fn write(self, high: bool) {
        if let Pin::Gpio16 = self {
            modify(RTC_GPIO_OUT, 1, u32::from(high));
            return;
        }
        let register = if high { GPIO_OUT_SET } else { GPIO_OUT_CLEAR };
        write(register, 1 << self.number());
    }

    pub fn is_high(self) -> bool {
        if let Pin::Gpio16 = self {
            return read(RTC_GPIO_IN) & 1 != 0;
        }
        read(GPIO_IN) & (1 << self.number()) != 0
    }
}

fn set_gpio16_mode(mode: Mode) -> Result<(), NoPullUp> {
    if mode == Mode::InputPullUp {
        return Err(NoPullUp);
    }
    modify(PAD_XPD_DCDC_CONF, 0x43, 0x1);
    modify(RTC_GPIO_CONF, 1, 0);
    modify(RTC_GPIO_ENABLE, 1, u32::from(mode == Mode::Output));
    Ok(())
}

/// The analog input (A0 / TOUT), 0..=1023 for 0 to 1 V at the chip pin.
pub fn read_adc() -> u16 {
    esp8266_sys::system_adc_read()
}
