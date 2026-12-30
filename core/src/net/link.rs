//! State shared between the SDK's callbacks and the `embassy-net` driver.

use core::cell::{RefCell, UnsafeCell};
use core::task::Waker;

use critical_section::Mutex;
use heapless::Deque;

use super::abi::{self, Netif, Pbuf};

/// Largest Ethernet frame, header included.
pub const FRAME: usize = 1514;
/// Received frames waiting for the stack. They are the driver's own buffers, so
/// holding many would starve it.
pub const RECEIVE_QUEUE: usize = 4;
const TRANSMIT_SLOTS: usize = 2;

pub struct Link {
    /// The station interface, once the SDK has added it.
    pub station: *mut Netif,
    pub up: bool,
    pub received: Deque<*mut Pbuf, RECEIVE_QUEUE>,
    busy: [bool; TRANSMIT_SLOTS],
    pub receive_waker: Option<Waker>,
    pub transmit_waker: Option<Waker>,
    pub state_waker: Option<Waker>,
}

// SAFETY: the pointers are only used under the lock or by their current owner.
unsafe impl Send for Link {}

static LINK: Mutex<RefCell<Link>> = Mutex::new(RefCell::new(Link {
    station: core::ptr::null_mut(),
    up: false,
    received: Deque::new(),
    busy: [false; TRANSMIT_SLOTS],
    receive_waker: None,
    transmit_waker: None,
    state_waker: None,
}));

/// Runs `f` with the shared state. Do not call into the SDK from `f`.
pub fn with<R>(f: impl FnOnce(&mut Link) -> R) -> R {
    critical_section::with(|cs| f(&mut LINK.borrow_ref_mut(cs)))
}

pub fn wake(waker: Option<Waker>) {
    if let Some(waker) = waker {
        waker.wake();
    }
}

#[repr(C, align(4))]
struct Frame {
    header: Pbuf,
    data: [u8; abi::HEADROOM + FRAME + 16],
}

struct Slot(UnsafeCell<Frame>);
// SAFETY: a slot is used by whoever claimed it, then by the WiFi driver until
// it calls `pbuf_free`.
unsafe impl Sync for Slot {}

static SLOTS: [Slot; TRANSMIT_SLOTS] = [const {
    Slot(UnsafeCell::new(Frame {
        header: Pbuf::EMPTY,
        data: [0; abi::HEADROOM + FRAME + 16],
    }))
}; TRANSMIT_SLOTS];

impl Link {
    pub fn has_free_slot(&self) -> bool {
        self.busy.contains(&false)
    }

    pub fn claim_slot(&mut self) -> Option<usize> {
        let index = self.busy.iter().position(|busy| !busy)?;
        *self.busy.get_mut(index)? = true;
        Some(index)
    }

    pub fn release_slot(&mut self, index: usize) {
        if let Some(busy) = self.busy.get_mut(index) {
            *busy = false;
        }
    }
}

/// The slot whose packet buffer is `pbuf`.
pub fn slot_of(pbuf: *mut Pbuf) -> Option<usize> {
    SLOTS
        .iter()
        .position(|slot| core::ptr::eq(slot.0.get().cast::<Pbuf>(), pbuf))
}

/// Lets `fill` write a frame of `length` bytes into a claimed slot, and returns
/// the packet buffer that describes it.
///
/// # Safety
/// The caller must have claimed `index` and not yet handed it to the driver.
pub unsafe fn prepare<R>(
    index: usize,
    length: usize,
    fill: impl FnOnce(&mut [u8]) -> R,
) -> (R, *mut Pbuf) {
    let length = length.min(FRAME);
    // SAFETY: the claim makes this the only reference to the slot.
    let frame = unsafe { &mut *SLOTS[index % TRANSMIT_SLOTS].0.get() };
    let data = &mut frame.data[abi::HEADROOM..][..length];
    let result = fill(data);
    frame.header = Pbuf {
        payload: data.as_mut_ptr(),
        total_length: length as u16,
        length: length as u16,
        ..Pbuf::EMPTY
    };
    (result, &raw mut frame.header)
}
