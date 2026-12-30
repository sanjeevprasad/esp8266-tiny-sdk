//! The two lwIP 1.4 structures the SDK libraries read and write. The layout
//! follows the SDK headers built with its options (DHCP, hostname and IGMP).

use core::ffi::c_void;
use core::mem::{offset_of, size_of};

pub const STATUS_OK: i8 = 0;
pub const STATUS_MEMORY: i8 = -1;
pub const STATUS_ABORTED: i8 = -8;

pub const FLAG_UP: u8 = 0x01;
pub const FLAG_LINK_UP: u8 = 0x10;

pub const PBUF_RAM: u8 = 0;
pub const PBUF_REF: u8 = 2;

/// Room the WiFi driver needs in front of a frame for its own headers.
pub const HEADROOM: usize = 36;

pub type InitFn = extern "C" fn(*mut Netif) -> i8;
pub type InputFn = extern "C" fn(*mut Pbuf, *mut Netif) -> i8;
pub type LinkOutputFn = extern "C" fn(*mut Netif, *mut Pbuf) -> i8;

/// `struct netif`. Allocated by the SDK.
#[repr(C)]
pub struct Netif {
    pub next: *mut Netif,
    pub ip: u32,
    pub netmask: u32,
    pub gateway: u32,
    pub input: Option<InputFn>,
    pub output: *const c_void,
    pub link_output: Option<LinkOutputFn>,
    pub state: *mut c_void,
    pub dhcp: *mut c_void,
    pub dhcp_server: *mut c_void,
    pub dhcp_event: *const c_void,
    pub hostname: *const u8,
    pub mtu: u16,
    pub hardware_address_length: u8,
    pub hardware_address: [u8; 6],
    pub flags: u8,
    pub name: [u8; 2],
    pub number: u8,
    pub igmp_filter: *const c_void,
}

/// `struct pbuf`: a packet buffer.
#[repr(C)]
pub struct Pbuf {
    pub next: *mut Pbuf,
    pub payload: *mut u8,
    pub total_length: u16,
    pub length: u16,
    pub kind: u8,
    pub flags: u8,
    pub references: u16,
    /// The WiFi driver's receive buffer, if the frame lives in one.
    pub driver_buffer: *mut c_void,
}

impl Pbuf {
    pub const EMPTY: Self = Self {
        next: core::ptr::null_mut(),
        payload: core::ptr::null_mut(),
        total_length: 0,
        length: 0,
        kind: PBUF_RAM,
        flags: 0,
        references: 0,
        driver_buffer: core::ptr::null_mut(),
    };
}

// Offsets checked against the code in libmain.a.
const _: () = {
    assert!(offset_of!(Netif, output) == 20);
    assert!(offset_of!(Netif, link_output) == 24);
    assert!(offset_of!(Netif, state) == 28);
    assert!(offset_of!(Netif, dhcp_event) == 40);
    assert!(offset_of!(Netif, hostname) == 44);
    assert!(offset_of!(Netif, mtu) == 48);
    assert!(offset_of!(Netif, hardware_address_length) == 50);
    assert!(offset_of!(Netif, flags) == 57);
    assert!(offset_of!(Netif, name) == 58);
    assert!(offset_of!(Netif, number) == 60);
    assert!(offset_of!(Pbuf, total_length) == 8);
    assert!(size_of::<Pbuf>() == 20);
};
