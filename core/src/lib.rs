//! Reusable no_std components for ESP8266 firmware.

#![no_std]
// The critical section needs two Xtensa instructions.
#![cfg_attr(feature = "rt", feature(asm_experimental_arch))]

#[cfg(feature = "log")]
#[macro_use]
pub mod log;
#[cfg(feature = "bigflash")]
pub mod bigflash;
#[cfg(feature = "gpio")]
pub mod gpio;
#[cfg(feature = "net")]
pub mod net;
#[cfg(feature = "rt")]
pub mod rt;
#[cfg(feature = "slot")]
pub mod slot;
#[cfg(feature = "wifi")]
pub mod wifi;
