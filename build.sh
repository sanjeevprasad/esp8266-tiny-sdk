#!/bin/sh
# Compile, link and create the flash images in target/image/.
#   WIFI_SSID=name WIFI_PASS=secret ./build.sh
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

RUSTC_BOOTSTRAP=1 cargo build --release --workspace

out=target/xtensa-esp8266/release
rm -rf target/image
mkdir -p target/image

# The bootloader's second stage runs from a copy. It may only refer to ROM
# (0x4000xxxx) and to numbers, never to the RAM it is about to overwrite.
literals=$(xtensa-lx106-elf-nm "$out/boot" |
    awk '$3 == "_stage2_start" { start = $1 } $3 == "_stage2_literals_end" { end = $1 }
         END { print "0x" start, "0x" end }')
set -- $literals
if xtensa-lx106-elf-objdump -s -j .stage2 --start-address="$1" --stop-address="$2" "$out/boot" |
    awk '/^ 4010/ { for (i = 2; i <= 5; i++) if (length($i) == 8) print $i }' |
    grep -qE '^....(1040|fe3f|ff3f)$'; then
    echo "stage2 refers to memory it overwrites" >&2
    exit 1
fi

# The SDK points the CPU at vectors in IRAM. Check that they are really there.
if ! xtensa-lx106-elf-nm "$out/app" | grep -qi '^40100050 t _UserExceptionVector$'; then
    echo "the SDK exception vectors are missing from the app" >&2
    exit 1
fi

run_esptool --chip esp8266 elf2image -o target/image/boot- "$out/boot"
run_esptool --chip esp8266 elf2image --version 2 -o target/image/app.bin "$out/app"

size=$(wc -c < target/image/boot-0x00000.bin)
if [ "$size" -gt 4096 ]; then
    echo "bootloader is $size bytes, over its 4096 byte sector" >&2
    exit 1
fi
echo "bootloader: $size of 4096 bytes"
xtensa-lx106-elf-size -A "$out/app" | grep -E '^\.(data|rodata|bss|irom0\.text|text) '
