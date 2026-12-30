# esp8266-tiny-sdk-build

Host-side build helpers for ESP8266 firmware crates.

## Usage

Add the crate as a build dependency and call `esp8266_tiny_sdk_build::build()` from `build.rs`.

## Publishing

This crate is host-only. When publishing from a workspace with a custom target configured, select the detected host target explicitly.

## License

MIT; see `LICENSE`.
