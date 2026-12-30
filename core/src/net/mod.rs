//! SDK network support types, callbacks, and shared link state.

pub mod abi;
pub mod glue;
pub mod link;

#[cfg(feature = "embassy-net")]
mod driver;

#[cfg(feature = "embassy-net")]
pub use driver::{Received, Transmit, Wifi, keep_sdk_informed, random};
