//! Networking with `embassy-net`, in place of the SDK's lwIP. Station mode only.

use esp8266_tiny_sdk::net::{abi, glue, link};

use core::net::Ipv4Addr;
use core::task::Context;

use embassy_net::{Stack, StaticConfigV4};
use embassy_net_driver::{Capabilities, Driver, HardwareAddress, LinkState};
use esp8266_sys as sys;

/// The station interface as an `embassy-net` device.
pub struct Wifi;

impl Driver for Wifi {
    type RxToken<'a> = Received;
    type TxToken<'a> = Transmit;

    fn receive(&mut self, cx: &mut Context) -> Option<(Received, Transmit)> {
        link::with(|link| {
            link.receive_waker = Some(cx.waker().clone());
            link.transmit_waker = Some(cx.waker().clone());
            if link.received.is_empty() || !link.has_free_slot() {
                return None;
            }
            let slot = link.claim_slot()?;
            let pbuf = link.received.pop_front()?;
            Some((Received(pbuf), Transmit(slot)))
        })
    }

    fn transmit(&mut self, cx: &mut Context) -> Option<Transmit> {
        link::with(|link| {
            link.transmit_waker = Some(cx.waker().clone());
            if !link.up {
                return None;
            }
            link.claim_slot().map(Transmit)
        })
    }

    fn link_state(&mut self, cx: &mut Context) -> LinkState {
        link::with(|link| {
            link.state_waker = Some(cx.waker().clone());
            if link.up {
                LinkState::Up
            } else {
                LinkState::Down
            }
        })
    }

    fn capabilities(&self) -> Capabilities {
        let mut capabilities = Capabilities::default();
        capabilities.max_transmission_unit = link::FRAME;
        capabilities
    }

    fn hardware_address(&self) -> HardwareAddress {
        let mut address = [0; 6];
        // SAFETY: the SDK writes six bytes.
        unsafe { sys::wifi_get_macaddr(sys::STATION_IF, address.as_mut_ptr()) };
        HardwareAddress::Ethernet(address)
    }
}

/// A received frame, still in the WiFi driver's buffer.
pub struct Received(*mut abi::Pbuf);

impl embassy_net_driver::RxToken for Received {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, f: F) -> R {
        // SAFETY: this token owns the buffer until it is dropped.
        let frame = unsafe {
            let pbuf = &*self.0;
            core::slice::from_raw_parts_mut(pbuf.payload, usize::from(pbuf.length))
        };
        f(frame)
    }
}

impl Drop for Received {
    fn drop(&mut self) {
        glue::pbuf_free(self.0);
    }
}

/// A claimed transmit buffer.
pub struct Transmit(usize);

impl embassy_net_driver::TxToken for Transmit {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, length: usize, f: F) -> R {
        let index = self.0;
        // SAFETY: this token holds the claim on the slot.
        let (result, pbuf) = unsafe { link::prepare(index, length, f) };
        let station = link::with(|link| if link.up { Some(link.station) } else { None });
        let Some(station) = station else {
            return result;
        };
        // SAFETY: the interface is live while the link is up.
        let Some(output) = (unsafe { station.as_ref() }).and_then(|netif| netif.link_output) else {
            return result;
        };
        if output(station, pbuf) == abi::STATUS_OK {
            // The driver now owns the slot and frees it with `pbuf_free`.
            core::mem::forget(self);
        }
        result
    }
}

impl Drop for Transmit {
    fn drop(&mut self) {
        link::with(|link| link.release_slot(self.0));
    }
}

/// A random number from the radio's hardware generator.
pub fn random() -> u64 {
    const RANDOM: *const u32 = 0x3FF2_0E44 as *const u32;
    // SAFETY: a read-only hardware register.
    let (high, low) = unsafe { (RANDOM.read_volatile(), RANDOM.read_volatile()) };
    (u64::from(high) << 32) | u64::from(low)
}

/// Gives the SDK the address the stack obtained, so that it reports the station
/// as connected.
fn announce(config: Option<&StaticConfigV4>) {
    let station = link::with(|link| link.station);
    // SAFETY: the SDK's interface, changed only from SDK tasks like this one.
    let Some(netif) = (unsafe { station.as_mut() }) else {
        return;
    };
    let word = |address: Ipv4Addr| u32::from_le_bytes(address.octets());
    let previous = (netif.ip, netif.netmask, netif.gateway);
    netif.ip = config.map_or(0, |c| word(c.address.address()));
    netif.netmask = config.map_or(0, |c| word(c.address.netmask()));
    netif.gateway = config.and_then(|c| c.gateway).map_or(0, word);
    if netif.ip == 0 {
        return;
    }
    // SAFETY: the pointers are valid for the call.
    unsafe { sys::system_station_got_ip_set(&previous.0, &previous.1, &previous.2) };
}

/// Keeps the SDK informed of the stack's address. Never returns.
pub async fn keep_sdk_informed(stack: Stack<'static>) -> ! {
    loop {
        stack.wait_config_up().await;
        announce(stack.config_v4().as_ref());
        stack.wait_config_down().await;
        announce(None);
    }
}
