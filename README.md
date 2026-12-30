# esp8266

Rust firmware for the ESP8266: Embassy, `embassy-net`, WiFi station, GPIO and a
two-slot bootloader. No C source and no Arduino.
Espressif's NONOS SDK 3.0.6 libraries run the radio; TCP/IP is Rust.

## Requirements

- Rust 1.100.1 (picked up from `rust-toolchain.toml`)
- `xtensa-lx106-elf-gcc` on `PATH`, used only for linking
- Python `esptool` (`python3 -m esptool`), or set `ESPTOOL` to its path.
  The old `esptool-ck` will not work.
- A board with 4 MB flash

## Use

```sh
WIFI_SSID=my-network WIFI_PASS=my-password ./build.sh
WIFI_SSID=my-network WIFI_PASS=my-password ./flash.sh /dev/ttyUSB0
```

To keep them in a `.env` file instead (ignored by git):

```sh
sh -c 'set -a; . ./.env; set +a; ./flash.sh /dev/ttyUSB0'
```

For an open network set `WIFI_PASS=`. The credentials are compiled into the
firmware. Read the log at 115200 baud.

The ROM and bootloader print at 74880 baud before that.

The demo blinks GPIO2, once a second prints the WiFi state, IP address, the
level of every pin and A0, answers ping, and echoes TCP on port 7777.

Add `PIN_TEST=1` to toggle GPIO0, 2, 4, 5, 12, 13, 14, 15 and 16 once a second.
**Disconnect anything wired to those pins first.**

## Bootloader and updates

`boot/` is a Rust port of the design of [rBoot](https://github.com/raburton/rboot).
It keeps rBoot's config and RTC layouts.

| Flash | Contents |
|---|---|
| `0x000000` | bootloader (one 4 KB sector) |
| `0x001000` | boot config |
| `0x002000` | slot 0 |
| `0x202000` | slot 1 |
| `0x3fb000` and up | SDK calibration and settings |

The same `app.bin` runs from either slot. Before starting a slot the bootloader
checks its segment addresses, XOR byte and a CRC32 of the whole image.

An update goes like this:

1. `rboot::update::Updater` writes the new image to the other slot, verifies it
   and asks for a trial boot. Restart.
2. The bootloader starts that slot **once**.
3. The app confirms itself once it has an IP address (at once if built without
   WiFi).
4. If it crashes first, or is not connected within 60 seconds, the next boot is
   the previous firmware. Power loss during a trial does the same.

**Not included:** downloading the image, and a signature check. The CRC finds
damage, not tampering. A power cut while the config sector is being rewritten
resets it to slot 0.

`./test.sh` runs the slot, image and update logic on this PC.

## Embassy

The SDK stays in charge. The executor runs from an SDK task and returns after
each pass, so a task must `.await` regularly or WiFi stalls and the watchdog
resets the chip. Do not use blocking delays.

- `src/rt/` executor, time driver (millisecond alarms), critical section and
  atomic loads and stores
- `src/net/` replaces the SDK's lwIP: the `embassy-net` driver and the functions
  Espressif's libraries expect

One TCP socket serves one connection, and a client that reconnects at once can be
refused until the socket is listening again. Use more sockets to avoid that, and
raise `StackResources` to match.

## Decoding a crash

A hardware fault prints `Fatal exception` and an address such as
`epc1=0x40219dec`. Find the source line, including inlined functions, with:

```sh
llvm-symbolizer --obj=target/xtensa-esp8266/release/app --inlines --pretty-print 0x40219dec
```

Use the build that is running on the board. The toolchain's own `addr2line` is
too old to read the debug information.

## Pins

| Pin | Note |
|---|---|
| GPIO0, GPIO2 | Must be high at boot |
| GPIO15 | Must be low at boot |
| GPIO1, GPIO3 | Serial TX and RX; using them as GPIO loses the serial port |
| GPIO16 | No pull-up, no interrupts |
| GPIO6-11 | Wired to the flash chip, not available |
| A0 | 0-1 V at the chip; many boards add a divider |

## Layout

- `core/src/` reusable non-Embassy `esp8266-tiny-sdk` library
- `examples/app/` demo firmware application and Embassy integration
- `esp8266-tiny-sdk-build/` host-side linker build helper
- `boot/` bootloader
- `esp8266-bootloader/` config, image checks and updater, shared by both (MIT, see `esp8266-bootloader/LICENSE`)
- `esp8266-sys/src` hand-written SDK declarations
- `esp8266-sys/vendor` SDK libraries, linker scripts and radio data
  (see `vendor/LICENSE`: use on ESP8266 only)

`vendor/ld/eagle.app.v6.ld` differs from Espressif's: entry point, slot address,
Rust code in flash, math routines taken from ROM, and the library list.

## Features

`full` enables all reusable non-Embassy modules and is enabled by default. Individual base features are `bigflash`, `gpio`, `log`, `net`, `rt`, `slot`, and `wifi`. Optional `embassy-net`, `embassy-executor`, and `embassy-time` features enable specific integrations, while the global `embassy` feature enables all three. The `examples/app` crate uses `features = ["embassy"]` and declares its direct Embassy dependencies.

## Limits

- No compare-and-swap. Use `portable-atomic` or a critical section.
- Station mode only: no access point, ESP-NOW is untested.
- The build uses `RUSTC_BOOTSTRAP` and a custom target. The `windowed` warning is
  expected, and a future Rust release may turn it into an error.
- Not yet here: interrupts, PWM, and serial receive.
