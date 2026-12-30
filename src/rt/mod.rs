//! What Embassy needs from the chip, built on the NONOS SDK.
//!
//! The SDK stays in charge: the executor runs from an SDK task and returns after
//! each pass, so WiFi keeps running. A task that never awaits will still starve
//! it and trigger the watchdog.

mod atomics;
mod lock;
mod time;

pub mod executor;
