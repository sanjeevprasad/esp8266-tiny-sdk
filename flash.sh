#!/bin/sh
# Build and write to a board with 4 MB flash.
#   WIFI_SSID=name WIFI_PASS=secret ./flash.sh /dev/ttyUSB0
set -eu
cd "$(dirname "$0")"

# The official Python esptool. Set ESPTOOL to use a particular executable.
run_esptool() {
    if [ -n "${ESPTOOL:-}" ]; then
        "$ESPTOOL" "$@"
        return
    fi
    python3 -m esptool "$@"
}
port=${1:?usage: ./flash.sh /dev/ttyUSB0}

./build.sh

vendor=esp8266-sys/vendor/bin
# Blanking 0x1000 resets the boot config, so slot 0 starts.
run_esptool --chip esp8266 --port "$port" --baud 460800 write-flash \
    --flash-size 4MB-c1 --flash-mode dio \
    0x00000 target/image/boot-0x00000.bin \
    0x01000 "$vendor/blank.bin" \
    0x02000 target/image/app.bin \
    0x3fb000 "$vendor/blank.bin" \
    0x3fc000 "$vendor/esp_init_data_default_v08.bin" \
    0x3fe000 "$vendor/blank.bin"
