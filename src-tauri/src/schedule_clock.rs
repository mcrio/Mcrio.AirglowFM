//! The weekly schedule's clock: tells the UI when a new minute starts, so it can check the start and
//! stop times. The UI can't time this itself, because webviews slow down or suspend the timers of
//! hidden windows. It looks at the wall clock instead of sleeping until the next minute, so a
//! changed clock or a wake from sleep is noticed within a second.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager};

const TICK_EVENT: &str = "schedule://tick";

/// Off until the UI turns it on (the schedule is off by default).
#[derive(Default)]
pub struct ScheduleClock {
    enabled: AtomicBool,
    started: AtomicBool,
}

pub fn set_enabled(app: &AppHandle, on: bool) {
    let clock = app.state::<ScheduleClock>();
    clock.enabled.store(on, Ordering::Relaxed);
    if on && !clock.started.swap(true, Ordering::Relaxed) {
        let handle = app.clone();
        if let Err(e) = std::thread::Builder::new().name("schedule-clock".into()).spawn(move || run(&handle)) {
            clock.started.store(false, Ordering::Relaxed);
            log::error!("can't start the schedule clock: {e}");
        }
    }
}

fn run(app: &AppHandle) {
    let mut last = minute();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let now = minute();
        if now == last {
            continue;
        }
        last = now;
        if app.state::<ScheduleClock>().enabled.load(Ordering::Relaxed)
            && let Err(e) = app.emit(TICK_EVENT, ())
        {
            log::warn!("can't emit the schedule tick: {e}");
        }
    }
}

/// Every time zone is a whole number of minutes from UTC, so this is also the local minute.
fn minute() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 60).unwrap_or_default()
}
