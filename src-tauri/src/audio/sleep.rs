//! The sleep timer: stops the radio after a while, fading it out over the last half minute.
//!
//! It runs on the audio control thread, not in the UI, because webviews slow down the timers of
//! hidden windows. Only one timer exists at a time and it is never saved.

use std::time::{Duration, Instant, SystemTime};

/// How long the music takes to fade out before the timer stops it.
const FADE: Duration = Duration::from_secs(30);

/// Two clocks, whichever is further: the monotonic one may stand still while the computer sleeps,
/// and the wall clock may be set back.
pub struct SleepTimer {
    length: Duration,
    started: Instant,
    started_wall: SystemTime,
    reported: Option<(u32, bool)>,
}

impl SleepTimer {
    pub fn new(length: Duration, now: Instant, wall: SystemTime) -> Self {
        Self { length, started: now, started_wall: wall, reported: None }
    }

    /// Time left; zero once the radio should stop.
    pub fn remaining(&self, now: Instant, wall: SystemTime) -> Duration {
        let passed =
            now.saturating_duration_since(self.started).max(wall.duration_since(self.started_wall).unwrap_or_default());
        self.length.saturating_sub(passed)
    }

    /// Minutes left, rounded up, and whether the music is fading out; only when that changed since
    /// the last call (so the UI hears of it once).
    pub fn report(&mut self, remaining: Duration) -> Option<(u32, bool)> {
        let report = (remaining.as_millis().div_ceil(60_000) as u32, remaining <= FADE);
        (self.reported != Some(report)).then(|| {
            self.reported = Some(report);
            report
        })
    }
}

/// Gain for the time left: 1 until the fade starts, then down to 0. Squared, like the volume slider,
/// so it sounds even.
pub fn fade_level(remaining: Duration) -> f32 {
    let x = (remaining.as_secs_f32() / FADE.as_secs_f32()).min(1.0);
    x * x
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn counts_down_and_reports_each_change_once() {
        let (now, wall) = (Instant::now(), SystemTime::now());
        let mut timer = SleepTimer::new(secs(120), now, wall);
        let mut heard = Vec::new();
        for s in 0..=130 {
            let left = timer.remaining(now + secs(s), wall + secs(s));
            heard.extend(timer.report(left).map(|r| (s, r)));
        }
        assert_eq!(heard, [(0, (2, false)), (60, (1, false)), (90, (1, true)), (120, (0, true))]);
    }

    #[test]
    fn counts_time_spent_asleep() {
        let (now, wall) = (Instant::now(), SystemTime::now());
        let timer = SleepTimer::new(secs(900), now, wall);
        // The monotonic clock stood still while the computer slept for an hour.
        assert_eq!(timer.remaining(now + secs(10), wall + secs(3600)), Duration::ZERO);
    }

    #[test]
    fn a_clock_set_back_does_not_extend_it() {
        let (now, wall) = (Instant::now(), SystemTime::now());
        let timer = SleepTimer::new(secs(900), now, wall);
        assert_eq!(timer.remaining(now + secs(600), wall - secs(3600)), secs(300));
    }

    #[test]
    fn fades_only_in_the_last_half_minute() {
        assert_eq!(fade_level(secs(900)), 1.0);
        assert_eq!(fade_level(secs(30)), 1.0);
        assert_eq!(fade_level(secs(15)), 0.25);
        assert_eq!(fade_level(Duration::ZERO), 0.0);
    }
}
