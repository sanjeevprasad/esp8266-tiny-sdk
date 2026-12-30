#!/bin/sh
# Test the bootloader logic on this PC against the firmware image.
set -eu
cd "$(dirname "$0")"

./build.sh
RBOOT_TEST_IMAGE="$PWD/target/image/app.bin" \
    cargo test -p esp8266-bootloader --target x86_64-unknown-linux-gnu -- --include-ignored
