//! `embassy-time`: the SDK's microsecond counter, and one SDK timer as the
//! alarm. Alarms have millisecond resolution.

use core::cell::{Cell, RefCell, UnsafeCell};
use core::ffi::c_void;
use core::task::Waker;

use critical_section::Mutex;
use embassy_time_driver::Driver;
use embassy_time_queue_utils::Queue;
use esp8266_sys as sys;

/// The counter wraps every 71 minutes, so wake at least this often to notice.
const LONGEST_SLEEP_MS: u64 = 60_000;

struct Alarm(UnsafeCell<sys::Timer>);
// SAFETY: only the SDK timer functions touch it, inside critical sections.
unsafe impl Sync for Alarm {}
static ALARM: Alarm = Alarm(UnsafeCell::new(sys::Timer::new()));

struct Clock {
    /// Counter value at the last reading, and the number of wraps.
    seen: Mutex<Cell<(u32, u32)>>,
    queue: Mutex<RefCell<Queue>>,
}

embassy_time_driver::time_driver_impl!(static CLOCK: Clock = Clock {
    seen: Mutex::new(Cell::new((0, 0))),
    queue: Mutex::new(RefCell::new(Queue::new())),
});

impl Clock {
    /// Wakes everything that is due and sets the alarm for the next one.
    fn rearm(&self) {
        critical_section::with(|cs| {
            let now = self.now();
            let next = self.queue.borrow_ref_mut(cs).next_expiration(now);
            let milliseconds = next
                .saturating_sub(now)
                .div_ceil(1000)
                .clamp(1, LONGEST_SLEEP_MS);
            // SAFETY: `init` has set up the static timer.
            unsafe {
                sys::ets_timer_disarm(ALARM.0.get());
                sys::ets_timer_arm_new(ALARM.0.get(), milliseconds as u32, false, true);
            }
        });
    }
}

impl Driver for Clock {
    fn now(&self) -> u64 {
        critical_section::with(|cs| {
            let seen = self.seen.borrow(cs);
            let (last, mut wraps) = seen.get();
            let counter = sys::system_get_time();
            if counter < last {
                wraps += 1;
            }
            seen.set((counter, wraps));
            (u64::from(wraps) << 32) | u64::from(counter)
        })
    }

    fn schedule_wake(&self, at: u64, waker: &Waker) {
        let earlier =
            critical_section::with(|cs| self.queue.borrow_ref_mut(cs).schedule_wake(at, waker));
        if earlier {
            self.rearm();
        }
    }
}

extern "C" fn on_alarm(_: *mut c_void) {
    CLOCK.rearm();
}

pub fn init() {
    // SAFETY: the timer is static and not armed yet.
    unsafe { sys::ets_timer_setfn(ALARM.0.get(), on_alarm, core::ptr::null_mut()) }
    CLOCK.rearm();
}
