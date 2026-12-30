//! Serial log on UART0 (GPIO1) at 115200 baud.

use core::fmt;

const UART0_CLKDIV: *mut u32 = 0x6000_0014 as *mut u32;
const APB_CLOCK_HZ: u32 = 80_000_000;
const BAUD: u32 = 115_200;

pub fn init() {
    // SAFETY: UART0 clock divider register, always mapped.
    unsafe { UART0_CLKDIV.write_volatile(APB_CLOCK_HZ / BAUD) }
}

pub struct Uart;

impl fmt::Write for Uart {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for byte in s.bytes() {
            esp8266_sys::uart_tx_one_char(byte);
        }
        Ok(())
    }
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {{
        use core::fmt::Write as _;
        // Writing to the UART cannot fail.
        let _ = write!($crate::log::Uart, $($arg)*);
    }};
}

#[macro_export]
macro_rules! println {
    ($($arg:tt)*) => {{
        use core::fmt::Write as _;
        // Writing to the UART cannot fail.
        let _ = write!($crate::log::Uart, "{}\r\n", format_args!($($arg)*));
    }};
}
