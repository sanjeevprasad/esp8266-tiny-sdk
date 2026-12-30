//! Declarations for ESP8266 NONOS SDK 3.0.6 and ROM functions.
//!
//! Written by hand from the SDK headers. Add only what is used, and check
//! struct layouts against the C compiler.

#![no_std]

use core::ffi::c_void;

pub const STATION_MODE: u8 = 0x01;
pub const STATION_IF: u8 = 0x00;

pub const STATION_IDLE: u8 = 0;
pub const STATION_CONNECTING: u8 = 1;
pub const STATION_WRONG_PASSWORD: u8 = 2;
pub const STATION_NO_AP_FOUND: u8 = 3;
pub const STATION_CONNECT_FAIL: u8 = 4;
pub const STATION_GOT_IP: u8 = 5;

pub const SYSTEM_PARTITION_BOOTLOADER: u32 = 1;
pub const SYSTEM_PARTITION_OTA_1: u32 = 2;
pub const SYSTEM_PARTITION_OTA_2: u32 = 3;
pub const SYSTEM_PARTITION_RF_CAL: u32 = 4;
pub const SYSTEM_PARTITION_PHY_DATA: u32 = 5;
pub const SYSTEM_PARTITION_SYSTEM_PARAMETER: u32 = 6;

#[repr(C)]
pub struct PartitionItem {
    pub kind: u32,
    pub addr: u32,
    pub size: u32,
}

#[repr(C)]
pub struct ScanThreshold {
    pub rssi: i8,
    pub authmode: u32,
}

#[repr(C)]
pub struct StationConfig {
    pub ssid: [u8; 32],
    pub password: [u8; 64],
    pub channel: u8,
    pub bssid_set: u8,
    pub bssid: [u8; 6],
    pub threshold: ScanThreshold,
    pub open_and_wep_mode_disable: bool,
    pub all_channel_scan: bool,
}

pub type TimerFn = extern "C" fn(arg: *mut c_void);

/// A message for an SDK task (`ETSEvent`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Event {
    pub signal: u32,
    pub parameter: u32,
}

pub type TaskFn = extern "C" fn(event: *mut Event);

/// `ETSTimer`. The SDK owns the contents once the timer is set up.
#[repr(C)]
pub struct Timer {
    next: *mut Timer,
    expire: u32,
    period: u32,
    func: Option<TimerFn>,
    arg: *mut c_void,
}

impl Timer {
    pub const fn new() -> Self {
        Self {
            next: core::ptr::null_mut(),
            expire: 0,
            period: 0,
            func: None,
            arg: core::ptr::null_mut(),
        }
    }
}

impl Default for Timer {
    fn default() -> Self {
        Self::new()
    }
}

const _: () = assert!(size_of::<StationConfig>() == 116);
const _: () = assert!(core::mem::offset_of!(StationConfig, threshold) == 104);
const _: () = assert!(core::mem::offset_of!(StationConfig, open_and_wep_mode_disable) == 112);
const _: () = assert!(size_of::<Timer>() == 20);
const _: () = assert!(size_of::<Event>() == 8);
const _: () = assert!(size_of::<PartitionItem>() == 12);

unsafe extern "C" {
    pub fn system_partition_table_regist(
        table: *const PartitionItem,
        count: u32,
        flash_size_map: u32,
    ) -> bool;
    pub fn system_init_done_cb(callback: extern "C" fn());
    pub safe fn system_restart();
    pub safe fn system_adc_read() -> u16;

    pub safe fn wifi_set_opmode_current(mode: u8) -> bool;
    pub fn wifi_station_set_config_current(config: *mut StationConfig) -> bool;
    pub safe fn wifi_station_connect() -> bool;
    pub safe fn wifi_station_get_connect_status() -> u8;
    pub fn wifi_get_macaddr(interface: u8, mac: *mut u8) -> bool;
    /// Tells the SDK the station has an address, passing the previous one.
    pub fn system_station_got_ip_set(ip: *const u32, netmask: *const u32, gateway: *const u32);
    /// Returns a received frame's buffer to the WiFi driver.
    pub fn system_pp_recycle_rx_pkt(buffer: *mut c_void);
    pub fn eagle_lwip_getif(interface: u8) -> *mut c_void;

    pub fn system_os_task(task: TaskFn, priority: u8, queue: *mut Event, length: u8) -> bool;
    pub safe fn system_os_post(priority: u8, signal: u32, parameter: u32) -> bool;
    pub safe fn system_get_time() -> u32;

    /// The SDK heap. `file` and `line` are only used for its diagnostics.
    pub fn pvPortMalloc(size: usize, file: *const u8, line: u32) -> *mut u8;
    pub fn vPortFree(pointer: *mut u8, file: *const u8, line: u32);

    pub fn ets_timer_disarm(timer: *mut Timer);

    /// These return 0 on success.
    pub fn spi_flash_read(address: u32, destination: *mut u32, bytes: u32) -> u32;
    pub fn spi_flash_write(address: u32, source: *const u32, bytes: u32) -> u32;
    pub safe fn spi_flash_erase_sector(sector: u16) -> u32;

    pub fn ets_timer_setfn(timer: *mut Timer, func: TimerFn, arg: *mut c_void);
    pub fn ets_timer_arm_new(timer: *mut Timer, time: u32, repeat: bool, is_ms: bool);

    /// ROM function: blocks until the UART FIFO accepts the byte.
    pub safe fn uart_tx_one_char(byte: u8) -> u32;
}
