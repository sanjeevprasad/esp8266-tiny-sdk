//! Runs the Embassy executor from an SDK task.

use core::cell::{Cell, UnsafeCell};

use critical_section::Mutex;
use embassy_executor::Spawner;
use embassy_executor::raw::Executor;
use esp8266_sys as sys;
use static_cell::StaticCell;

const PRIORITY: u8 = 0;
const QUEUE_LENGTH: usize = 4;

struct Global<T>(UnsafeCell<T>);
// SAFETY: written once in `start`, then used only by the SDK task.
unsafe impl<T> Sync for Global<T> {}

static QUEUE: Global<[sys::Event; QUEUE_LENGTH]> = Global(UnsafeCell::new(
    [sys::Event {
        signal: 0,
        parameter: 0,
    }; QUEUE_LENGTH],
));
static RUNNING: Global<Option<&'static Executor>> = Global(UnsafeCell::new(None));
static EXECUTOR: StaticCell<Executor> = StaticCell::new();
/// Set while a wake-up is queued, so that the queue cannot fill up.
static POSTED: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));

/// Called by Embassy, possibly from an interrupt, when a task becomes ready.
#[unsafe(export_name = "__pender")]
fn pender(_context: *mut ()) {
    critical_section::with(|cs| {
        let posted = POSTED.borrow(cs);
        if !posted.get() {
            posted.set(sys::system_os_post(PRIORITY, 0, 0));
        }
    });
}

extern "C" fn run(_event: *mut sys::Event) {
    critical_section::with(|cs| POSTED.borrow(cs).set(false));
    // SAFETY: only this task reads RUNNING after `start`.
    let Some(executor) = (unsafe { *RUNNING.0.get() }) else {
        return;
    };
    // SAFETY: never re-entered: SDK tasks do not preempt each other.
    unsafe { executor.poll() }
}

/// Starts the executor and lets `spawn` add the first tasks. Call once, after
/// the SDK has finished initialising.
pub fn start(spawn: impl FnOnce(Spawner)) {
    super::time::init();
    let executor: &'static Executor = EXECUTOR.init(Executor::new(core::ptr::null_mut()));
    // SAFETY: the task has not been registered yet, so nothing else reads these.
    let registered = unsafe {
        *RUNNING.0.get() = Some(executor);
        sys::system_os_task(run, PRIORITY, QUEUE.0.get().cast(), QUEUE_LENGTH as u8)
    };
    if !registered {
        println!("could not register the executor task");
        return;
    }
    spawn(executor.spawner());
}
