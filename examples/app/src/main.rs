#![no_std]
#![no_main]
// The critical section needs two Xtensa instructions.
#![feature(asm_experimental_arch)]

#[macro_use]
extern crate esp8266_tiny_sdk;

mod net;
mod rt;

use embassy_executor::{SpawnError, SpawnToken, Spawner};
use embassy_net::tcp::TcpSocket;
use embassy_net::{Stack, StackResources};
use embassy_time::{Duration, Ticker};
use esp8266_sys as sys;
use esp8266_tiny_sdk::gpio::{self, Mode, Pin};
use esp8266_tiny_sdk::{log, slot, wifi};
use static_cell::StaticCell;

const SSID: Option<&str> = option_env!("WIFI_SSID");
const PASSWORD: Option<&str> = option_env!("WIFI_PASS");
const WIFI_ENABLED: bool = SSID.is_some() && PASSWORD.is_some();
/// Build with PIN_TEST=1 to toggle every pin except the serial ones.
const PIN_TEST: bool = option_env!("PIN_TEST").is_some();

/// On-board LED on most ESP-12 modules.
const LED: Pin = Pin::Gpio2;
const INPUTS: [Pin; 5] = [
    Pin::Gpio4,
    Pin::Gpio5,
    Pin::Gpio12,
    Pin::Gpio13,
    Pin::Gpio14,
];
const TEST_OUTPUTS: [Pin; 9] = [
    Pin::Gpio0,
    Pin::Gpio2,
    Pin::Gpio4,
    Pin::Gpio5,
    Pin::Gpio12,
    Pin::Gpio13,
    Pin::Gpio14,
    Pin::Gpio15,
    Pin::Gpio16,
];

/// Sends back whatever it receives.
const ECHO_PORT: u16 = 7777;

/// Layout for 4 MB flash (SDK flash size map 6).
const FLASH_SIZE_MAP: u32 = 6;
static PARTITIONS: [sys::PartitionItem; 6] = [
    partition(sys::SYSTEM_PARTITION_BOOTLOADER, 0x0, 0x1000),
    partition(sys::SYSTEM_PARTITION_OTA_1, 0x1000, 0x6A000),
    partition(sys::SYSTEM_PARTITION_OTA_2, 0x10_1000, 0x6A000),
    partition(sys::SYSTEM_PARTITION_RF_CAL, 0x3F_B000, 0x1000),
    partition(sys::SYSTEM_PARTITION_PHY_DATA, 0x3F_C000, 0x1000),
    partition(sys::SYSTEM_PARTITION_SYSTEM_PARAMETER, 0x3F_D000, 0x3000),
];

const fn partition(kind: u32, addr: u32, size: u32) -> sys::PartitionItem {
    sys::PartitionItem { kind, addr, size }
}

#[unsafe(no_mangle)]
pub extern "C" fn user_pre_init() {
    // SAFETY: the table is static and the length matches.
    let registered = unsafe {
        sys::system_partition_table_regist(
            PARTITIONS.as_ptr(),
            PARTITIONS.len() as u32,
            FLASH_SIZE_MAP,
        )
    };
    if registered {
        return;
    }
    log::init();
    println!("partition table rejected: is the flash 4 MB?");
    loop {
        core::hint::spin_loop();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn user_init() {
    log::init();
    println!("\r\nhello from Rust");
    slot::report();
    setup_pins();
    setup_wifi();
    // SAFETY: the callback is a plain function with the expected signature.
    unsafe { sys::system_init_done_cb(on_init_done) }
}

fn setup_pins() {
    if PIN_TEST {
        for pin in TEST_OUTPUTS {
            set_mode(pin, Mode::Output);
        }
        return;
    }
    set_mode(LED, Mode::Output);
    for pin in INPUTS {
        set_mode(pin, Mode::InputPullUp);
    }
    set_mode(Pin::Gpio16, Mode::Input);
}

fn set_mode(pin: Pin, mode: Mode) {
    if pin.set_mode(mode).is_err() {
        println!("GPIO{} has no pull-up", pin.number());
    }
}

fn setup_wifi() {
    let (Some(ssid), Some(password)) = (SSID, PASSWORD) else {
        println!("WiFi off: build with WIFI_SSID and WIFI_PASS set");
        return;
    };
    if let Err(error) = wifi::configure(ssid, password) {
        println!("WiFi setup failed: {error}");
    }
}

extern "C" fn on_init_done() {
    if WIFI_ENABLED && let Err(error) = wifi::connect() {
        println!("WiFi connect failed: {error}");
    }
    rt::executor::start(spawn_tasks);
}

fn spawn_tasks(spawner: Spawner) {
    static RESOURCES: StaticCell<StackResources<4>> = StaticCell::new();
    let (stack, runner) = embassy_net::new(
        net::Wifi,
        embassy_net::Config::dhcpv4(Default::default()),
        RESOURCES.init(StackResources::new()),
        net::random(),
    );
    spawn(spawner, network(runner));
    spawn(spawner, announce(stack));
    spawn(spawner, status(stack));
    spawn(spawner, pins());
    spawn(spawner, echo(stack));
}

fn spawn<S>(spawner: Spawner, task: Result<SpawnToken<S>, SpawnError>) {
    let Ok(token) = task else {
        println!("could not start a task");
        return;
    };
    spawner.spawn(token);
}

#[embassy_executor::task]
async fn network(mut runner: embassy_net::Runner<'static, net::Wifi>) {
    runner.run().await
}

#[embassy_executor::task]
async fn announce(stack: Stack<'static>) {
    net::keep_sdk_informed(stack).await
}

/// Reports the connection once a second, and settles trial firmware. New
/// firmware counts as working once it has an address.
#[embassy_executor::task]
async fn status(stack: Stack<'static>) {
    let mut trial = slot::Trial::new();
    let mut second = Ticker::every(Duration::from_secs(1));
    loop {
        second.next().await;
        trial.tick(!WIFI_ENABLED || stack.is_config_up());
        let status = wifi::status();
        let Some(config) = stack.config_v4() else {
            println!("WiFi: {status}");
            continue;
        };
        let ip = config.address.address();
        println!("WiFi: {status}, IP {ip}");
    }
}

/// Blinks the LED and prints the pins, or toggles every pin in a pin test.
#[embassy_executor::task]
async fn pins() {
    let mut second = Ticker::every(Duration::from_secs(1));
    let mut level = false;
    loop {
        second.next().await;
        level = !level;
        if PIN_TEST {
            for pin in TEST_OUTPUTS {
                pin.write(level);
            }
            println!("pin test: outputs {}", if level { "high" } else { "low" });
            continue;
        }
        LED.write(level);
        report_pins();
    }
}

#[embassy_executor::task]
async fn echo(stack: Stack<'static>) {
    static RECEIVE: StaticCell<[u8; 2920]> = StaticCell::new();
    static SEND: StaticCell<[u8; 2920]> = StaticCell::new();
    static DATA: StaticCell<[u8; 1024]> = StaticCell::new();
    let data = DATA.init([0; 1024]);
    let mut socket = TcpSocket::new(stack, RECEIVE.init([0; 2920]), SEND.init([0; 2920]));
    socket.set_timeout(Some(Duration::from_secs(30)));
    loop {
        stack.wait_config_up().await;
        if socket.accept(ECHO_PORT).await.is_ok() {
            serve(&mut socket, data).await;
        }
        socket.abort();
        // Sends the reset before the socket is reused.
        if socket.flush().await.is_err() {
            println!("echo: could not close the connection");
        }
    }
}

/// Echoes until the other side closes or the connection fails.
async fn serve(socket: &mut TcpSocket<'_>, data: &mut [u8]) {
    loop {
        let Ok(length @ 1..) = socket.read(data).await else {
            // Let anything still queued go out before the connection is reset.
            if socket.flush().await.is_err() {
                println!("echo: reply not delivered");
            }
            return;
        };
        let mut rest = data.get(..length).unwrap_or_default();
        while !rest.is_empty() {
            let Ok(sent) = socket.write(rest).await else {
                return;
            };
            rest = rest.get(sent..).unwrap_or_default();
        }
    }
}

/// Prints the level of every pin, whatever its mode, and the analog input.
fn report_pins() {
    for pin in gpio::ALL {
        let number = pin.number();
        let level = u8::from(pin.is_high());
        print!("{number}={level} ");
    }
    println!("A0={}", gpio::read_adc());
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("{info}");
    sys::system_restart();
    // The restart happens once control returns to the SDK; the watchdog covers this loop.
    loop {
        core::hint::spin_loop();
    }
}
