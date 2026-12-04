//! macOS: `IORegisterForSystemPower` on a thread that runs a CFRunLoop. `kIOMessageSystemHasPoweredOn` is the wake. The system waits (up to 30 s) for every client to answer the messages that ask
//! leave to sleep (`kIOMessageCanSystemSleep`, `kIOMessageSystemWillSleep`), so those are answered at once with `IOAllowPowerChange`: the engine never holds a sleep back.
//! Bound by hand (IOKit and CoreFoundation are system libraries): five functions, no crate.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

type Port = *mut c_void;
type Callback = extern "C" fn(refcon: *mut c_void, service: u32, message: u32, argument: *mut c_void);

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IORegisterForSystemPower(refcon: *mut c_void, port: *mut Port, callback: Callback, notifier: *mut u32) -> u32;
    fn IOAllowPowerChange(root: u32, id: isize) -> i32;
    fn IONotificationPortGetRunLoopSource(port: Port) -> *mut c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: *const c_void;
    fn CFRunLoopGetCurrent() -> *mut c_void;
    fn CFRunLoopAddSource(run_loop: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopRun();
}

const CAN_SYSTEM_SLEEP: u32 = 0xe000_0270;
const SYSTEM_WILL_SLEEP: u32 = 0xe000_0280;
const SYSTEM_HAS_POWERED_ON: u32 = 0xe000_0300;

/// What the system's message asks of us.
#[derive(Debug, PartialEq, Eq)]
enum Reaction {
    /// The machine woke.
    Wake,
    /// The system asks leave to sleep: answer yes.
    Allow,
    /// Not ours.
    Ignore,
}

fn react(message: u32) -> Reaction {
    match message {
        SYSTEM_HAS_POWERED_ON => Reaction::Wake,
        CAN_SYSTEM_SLEEP | SYSTEM_WILL_SLEEP => Reaction::Allow,
        _ => Reaction::Ignore,
    }
}

/// What the callback needs, leaked once per watch (the registration lasts as long as the process).
struct State {
    on_wake: Box<dyn Fn() + Send + Sync>,
    /// The root power domain's connection, which `IOAllowPowerChange` is answered on; set before the run loop starts.
    root: AtomicU32,
}

extern "C" fn callback(refcon: *mut c_void, _service: u32, message: u32, argument: *mut c_void) {
    // SAFETY: `refcon` is the leaked `State` of `watch`, never freed.
    let state = unsafe { &*refcon.cast::<State>() };
    match react(message) {
        Reaction::Wake => (state.on_wake)(),
        // SAFETY: the root was registered by this process; the notification id is the message's argument, as IOKit documents.
        Reaction::Allow => unsafe {
            IOAllowPowerChange(state.root.load(Ordering::SeqCst), argument as isize);
        },
        Reaction::Ignore => {}
    }
}

pub(super) fn watch(on_wake: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
    let state: &'static State = Box::leak(Box::new(State { on_wake, root: AtomicU32::new(0) }));
    let (told, heard) = std::sync::mpsc::channel::<Result<(), String>>();
    std::thread::Builder::new()
        .name("rundr-power".into())
        .spawn(move || {
            let mut port: Port = std::ptr::null_mut();
            let mut notifier = 0u32;
            // SAFETY: the out-pointers are live locals; `state` is 'static.
            let root = unsafe { IORegisterForSystemPower(std::ptr::from_ref(state).cast_mut().cast(), &mut port, callback, &mut notifier) };
            if root == 0 || port.is_null() {
                let _ = told.send(Err("IORegisterForSystemPower refused".to_owned()));
                return;
            }
            state.root.store(root, Ordering::SeqCst);
            // SAFETY: the port is the one just made; the run loop is this thread's own and runs for good.
            unsafe {
                CFRunLoopAddSource(CFRunLoopGetCurrent(), IONotificationPortGetRunLoopSource(port), kCFRunLoopCommonModes);
            }
            let _ = told.send(Ok(()));
            // SAFETY: as above.
            unsafe { CFRunLoopRun() };
        })
        .map_err(|e| format!("the power thread did not start: {e}"))?;
    heard.recv().unwrap_or_else(|_| Err("the power thread ended".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three messages the engine acts on, and that anything else (a `kIOMessageSystemWillPowerOn`, a device's) is left alone.
    #[test]
    fn only_the_wake_wakes_and_only_the_sleep_asks_are_answered() {
        assert_eq!(react(SYSTEM_HAS_POWERED_ON), Reaction::Wake);
        assert_eq!(react(CAN_SYSTEM_SLEEP), Reaction::Allow);
        assert_eq!(react(SYSTEM_WILL_SLEEP), Reaction::Allow);
        assert_eq!(react(0xe000_0320), Reaction::Ignore);
        assert_eq!(react(0), Reaction::Ignore);
    }

    /// The system takes the registration: a root domain connection and a notification port come back and the run loop starts. (The wake itself needs a real sleep.)
    #[test]
    fn the_system_takes_the_registration() {
        watch(Box::new(|| {})).expect("registered for the system's power messages");
    }
}
