//! The functions the SDK libraries expect from lwIP. Frames go to
//! `embassy-net` instead, and the SDK is told about the link and the address.
//!
//! How the libraries use these follows esp82xx-nonos-linklayer by D. Gauchard,
//! the bridge used by the ESP8266 Arduino core.

use core::ffi::c_void;
use core::sync::atomic::{AtomicPtr, Ordering};

use esp8266_sys as sys;

use super::abi::{self, InitFn, InputFn, Netif, Pbuf};
use super::link;

#[unsafe(no_mangle)]
static ethbroadcast: [u8; 6] = [0xff; 6];

/// The SDK reads this.
#[unsafe(no_mangle)]
static netif_default: AtomicPtr<Netif> = AtomicPtr::new(core::ptr::null_mut());

/// Marks the link up or down and drops anything still queued when it goes down.
fn set_link(netif: *mut Netif, up: bool) {
    // SAFETY: the SDK passes its own live interface.
    let Some(interface) = (unsafe { netif.as_mut() }) else {
        return;
    };
    if up {
        interface.flags |= abi::FLAG_UP | abi::FLAG_LINK_UP;
    } else {
        interface.flags &= !(abi::FLAG_UP | abi::FLAG_LINK_UP);
    }
    let waker = link::with(|link| {
        if !core::ptr::eq(link.station, netif) {
            return None;
        }
        link.up = up;
        link.state_waker.take()
    });
    link::wake(waker);
    if up {
        return;
    }
    while let Some(pbuf) = link::with(|link| link.received.pop_front()) {
        pbuf_free(pbuf);
    }
}

#[unsafe(no_mangle)]
extern "C" fn lwip_init() {}

#[unsafe(no_mangle)]
extern "C" fn netif_add(
    netif: *mut Netif,
    ip: *const u32,
    netmask: *const u32,
    gateway: *const u32,
    state: *mut c_void,
    init: InitFn,
    input: InputFn,
) -> *mut Netif {
    // SAFETY: the SDK passes an interface it has just allocated.
    let Some(interface) = (unsafe { netif.as_mut() }) else {
        return core::ptr::null_mut();
    };
    interface.flags = 0;
    interface.dhcp = core::ptr::null_mut();
    interface.dhcp_server = core::ptr::null_mut();
    interface.igmp_filter = core::ptr::null();
    interface.state = state;
    interface.input = Some(input);
    // SAFETY: a lookup in the SDK's interface table.
    let station = unsafe { sys::eagle_lwip_getif(sys::STATION_IF) };
    let is_station = core::ptr::eq(station.cast(), netif);
    interface.number = u8::from(!is_station);
    if init(netif) != abi::STATUS_OK {
        return core::ptr::null_mut();
    }
    if is_station {
        link::with(|link| link.station = netif);
    }
    netif_set_addr(netif, ip, netmask, gateway);
    netif
}

#[unsafe(no_mangle)]
extern "C" fn netif_set_addr(
    netif: *mut Netif,
    ip: *const u32,
    netmask: *const u32,
    gateway: *const u32,
) {
    // SAFETY: the SDK passes its own interface and addresses, or null.
    unsafe {
        let Some(interface) = netif.as_mut() else {
            return;
        };
        interface.ip = ip.as_ref().copied().unwrap_or(0);
        interface.netmask = netmask.as_ref().copied().unwrap_or(0);
        interface.gateway = gateway.as_ref().copied().unwrap_or(0);
    }
}

#[unsafe(no_mangle)]
extern "C" fn netif_remove(netif: *mut Netif) {
    set_link(netif, false);
    link::with(|link| {
        if core::ptr::eq(link.station, netif) {
            link.station = core::ptr::null_mut();
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn netif_set_default(netif: *mut Netif) {
    netif_default.store(netif, Ordering::Relaxed);
}

/// The SDK may bring the interface up before it has joined a network, so the
/// link only counts as up once `dhcp_start` says so.
#[unsafe(no_mangle)]
extern "C" fn netif_set_up(netif: *mut Netif) {
    // SAFETY: the SDK passes its own live interface.
    if let Some(interface) = unsafe { netif.as_mut() } {
        interface.flags |= abi::FLAG_UP;
    }
}

#[unsafe(no_mangle)]
extern "C" fn netif_set_down(netif: *mut Netif) {
    set_link(netif, false);
}

/// Called by the SDK when the station has joined a network.
#[unsafe(no_mangle)]
extern "C" fn dhcp_start(netif: *mut Netif) -> i8 {
    set_link(netif, true);
    abi::STATUS_OK
}

#[unsafe(no_mangle)]
extern "C" fn dhcp_stop(netif: *mut Netif) {
    set_link(netif, false);
}

#[unsafe(no_mangle)]
extern "C" fn dhcp_release(netif: *mut Netif) -> i8 {
    set_link(netif, false);
    abi::STATUS_OK
}

#[unsafe(no_mangle)]
extern "C" fn dhcp_cleanup(_netif: *mut Netif) {}

// Access point mode is not supported.
#[unsafe(no_mangle)]
extern "C" fn dhcps_start(_info: *mut c_void) {}

#[unsafe(no_mangle)]
extern "C" fn dhcps_stop() {}

#[unsafe(no_mangle)]
extern "C" fn espconn_init() {}

#[unsafe(no_mangle)]
extern "C" fn sys_timeout(_milliseconds: u32, _handler: *const c_void, _argument: *mut c_void) {}

#[unsafe(no_mangle)]
extern "C" fn sys_check_timeouts() {}

#[unsafe(no_mangle)]
extern "C" fn sys_untimeout(_handler: *const c_void, _argument: *mut c_void) {}

#[unsafe(no_mangle)]
extern "C" fn etharp_output(_netif: *mut Netif, _pbuf: *mut Pbuf, _address: *const u32) -> i8 {
    abi::STATUS_ABORTED
}

/// A frame has arrived. Queue it, or drop it if there is no room.
#[unsafe(no_mangle)]
extern "C" fn ethernet_input(pbuf: *mut Pbuf, netif: *mut Netif) -> i8 {
    let (queued, waker) = link::with(|link| {
        if !core::ptr::eq(link.station, netif) || link.received.push_back(pbuf).is_err() {
            return (false, None);
        }
        (true, link.receive_waker.take())
    });
    if !queued {
        pbuf_free(pbuf);
    }
    link::wake(waker);
    abi::STATUS_OK
}

#[unsafe(no_mangle)]
extern "C" fn pbuf_alloc(_layer: u32, length: u32, kind: u32) -> *mut Pbuf {
    let length = length as u16;
    let data = if kind as u8 == abi::PBUF_REF {
        0
    } else {
        abi::HEADROOM + usize::from(length)
    };
    // SAFETY: the SDK heap returns word-aligned memory or null.
    let memory = unsafe { sys::pvPortMalloc(size_of::<Pbuf>() + data, core::ptr::null(), 0) };
    if memory.is_null() {
        return core::ptr::null_mut();
    }
    let payload = if data == 0 {
        core::ptr::null_mut()
    } else {
        // SAFETY: the allocation is `data` bytes longer than the header.
        unsafe { memory.add(size_of::<Pbuf>() + abi::HEADROOM) }
    };
    let pbuf = memory.cast::<Pbuf>();
    // SAFETY: freshly allocated and large enough for the header.
    unsafe {
        pbuf.write(Pbuf {
            payload,
            total_length: length,
            length,
            kind: kind as u8,
            references: 1,
            ..Pbuf::EMPTY
        });
    }
    pbuf
}

#[unsafe(no_mangle)]
extern "C" fn pbuf_ref(pbuf: *mut Pbuf) {
    // SAFETY: the SDK passes a live packet buffer.
    if let Some(pbuf) = unsafe { pbuf.as_mut() } {
        pbuf.references += 1;
    }
}

/// Drops one reference to each buffer of the chain, freeing those with none left.
#[unsafe(no_mangle)]
pub(super) extern "C" fn pbuf_free(mut pbuf: *mut Pbuf) -> u8 {
    let mut freed = 0;
    // SAFETY: the caller owns a reference to every buffer reached here.
    while let Some(current) = unsafe { pbuf.as_mut() } {
        if current.references > 1 {
            current.references -= 1;
            break;
        }
        let next = current.next;
        release(pbuf, current.driver_buffer);
        freed += 1;
        pbuf = next;
    }
    freed
}

fn release(pbuf: *mut Pbuf, driver_buffer: *mut c_void) {
    if let Some(index) = link::slot_of(pbuf) {
        let waker = link::with(|link| {
            link.release_slot(index);
            link.transmit_waker.take()
        });
        link::wake(waker);
        return;
    }
    // SAFETY: everything else came from `pbuf_alloc`, possibly with a driver
    // buffer attached by the SDK.
    unsafe {
        if !driver_buffer.is_null() {
            sys::system_pp_recycle_rx_pkt(driver_buffer);
        }
        sys::vPortFree(pbuf.cast(), core::ptr::null(), 0);
    }
}

#[unsafe(no_mangle)]
extern "C" fn pbuf_copy(to: *mut Pbuf, from: *const Pbuf) -> i8 {
    // SAFETY: the SDK passes live packet buffers.
    let Some(to) = (unsafe { to.as_mut() }) else {
        return abi::STATUS_MEMORY;
    };
    let mut written = 0;
    let mut from = from;
    // SAFETY: as above; `next` links stay within the chain.
    while let Some(part) = unsafe { from.as_ref() } {
        let length = usize::from(part.length);
        if written + length > usize::from(to.length) {
            return abi::STATUS_MEMORY;
        }
        // SAFETY: both ranges are inside their buffers.
        unsafe { to.payload.add(written).copy_from(part.payload, length) };
        written += length;
        from = part.next;
    }
    abi::STATUS_OK
}
