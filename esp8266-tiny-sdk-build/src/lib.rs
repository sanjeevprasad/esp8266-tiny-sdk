//! Host-side build helpers for ESP8266 firmware crates.

use std::{env, path::PathBuf};

/// Configures linker arguments and rebuild tracking using the SDK's Cargo metadata.
///
/// # Panics
///
/// Panics if neither `ESP8266_SDK_VENDOR_DIR` nor the SDK metadata provided by
/// `esp8266-sys` is available.
pub fn build() {
    let vendor_dir = env::var("ESP8266_SDK_VENDOR_DIR")
        .or_else(|_| env::var("DEP_ESP8266_NONOS_SDK_VENDOR_DIR"))
        .expect("ESP8266_SDK_VENDOR_DIR or DEP_ESP8266_NONOS_SDK_VENDOR_DIR must be set");
    let vendor_dir = PathBuf::from(vendor_dir);

    for arg in [
        "-Teagle.app.v6.ld",
        "-nostartfiles",
        "-Wl,--gc-sections",
        "-Wl,--no-check-sections",
        "-Wl,-static",
        "-Wl,-u,call_user_start",
        "-Wl,--wrap=Cache_Read_Enable",
    ] {
        println!("cargo::rustc-link-arg-bins={arg}");
    }

    println!(
        "cargo::rustc-link-search=native={}",
        vendor_dir.join("lib").display()
    );
    println!(
        "cargo::rustc-link-search=native={}",
        vendor_dir.join("ld").display()
    );
    println!(
        "cargo::rerun-if-changed={}",
        vendor_dir.join("ld").display()
    );
}
