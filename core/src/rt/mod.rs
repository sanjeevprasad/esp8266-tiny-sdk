//! Low-level runtime support for ESP8266 firmware.

mod atomics;
mod lock;

#[cfg(feature = "embassy-time")]
pub mod time;

#[cfg(feature = "embassy-executor")]
pub mod executor;
