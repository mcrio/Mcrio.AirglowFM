//! Two-slot mixer that crossfades from the playing station to the next one.
//!
//! Lives inside the cpal callback, so it is real-time safe: no allocation, no locks, no logging.
//! Sources arrive and leave through lock-free queues; retired sources are sent back to the
//! control thread (the "graveyard") so their buffers are freed outside the callback.
//!
//! Timeline of a station switch:
//! 1. `Play(next)` arrives while `current` keeps playing at full volume.
//! 2. When `next` has buffered `prefill` samples, both fade over `crossfade` frames
//!    (equal-power curve, so the loudness stays even through the middle).
//! 3. `current` is retired; `next` becomes `current`.
//!
//! If `next` fails before it ever plays (its decoder gives up), `current` fades out too,
//! so the user never keeps hearing a station the UI no longer shows.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rtrb::{Consumer, Producer};

/// How long a crossfade between two stations takes.
pub const CROSSFADE_SECS: f32 = 1.0;
/// Fade-out on stop, and fade-in of the first station (avoids clicks).
pub const SHORT_FADE_SECS: f32 = 0.25;

/// One station's decoded audio (interleaved stereo f32 at the device rate).
pub struct Source {
    consumer: Consumer<f32>,
    /// Tells the decoder thread to stop. Set when the source is retired.
    cancel: Arc<AtomicBool>,
    /// Playing (false while buffering, at the start and after an underrun).
    started: bool,
    ever_started: bool,
    /// Fade position 0..=1 and where it is heading.
    level: f32,
    target: f32,
    step: f32,
}

impl Source {
    pub fn new(consumer: Consumer<f32>, cancel: Arc<AtomicBool>) -> Self {
        Self { consumer, cancel, started: false, ever_started: false, level: 0.0, target: 0.0, step: 0.0 }
    }

    fn fade_to(&mut self, target: f32, frames: f32) {
        self.target = target;
        self.step = 1.0 / frames.max(1.0);
    }

    fn faded_out(&self) -> bool {
        self.target == 0.0 && self.level <= 0.0
    }

    /// The decoder has exited and everything it produced has been played.
    fn finished(&self) -> bool {
        self.consumer.is_abandoned() && self.consumer.slots() < 2
    }

    fn update_buffering(&mut self, prefill: usize) {
        if !self.started {
            let slots = self.consumer.slots();
            // Start once prefilled, or play out whatever is left if the decoder is gone.
            if slots >= prefill || (self.consumer.is_abandoned() && slots >= 2) {
                self.started = true;
                self.ever_started = true;
            }
        }
    }

    #[inline]
    fn next_frame(&mut self) -> (f32, f32) {
        let (l, r) = if self.started && self.consumer.slots() >= 2 {
            (self.consumer.pop().unwrap_or(0.0), self.consumer.pop().unwrap_or(0.0))
        } else {
            // Underrun: rebuffer before resuming, rather than stuttering.
            self.started = false;
            (0.0, 0.0)
        };
        if self.level < self.target {
            self.level = (self.level + self.step).min(self.target);
        } else if self.level > self.target {
            self.level = (self.level - self.step).max(self.target);
        }
        // Equal-power curve: at the crossfade midpoint each side is at -3 dB.
        let w = (self.level * std::f32::consts::FRAC_PI_2).sin();
        (l * w, r * w)
    }
}

pub enum MixerMsg {
    Play(Source),
    Stop,
}

pub struct Mixer {
    prefill: usize,
    crossfade_frames: f32,
    short_fade_frames: f32,
    current: Option<Source>,
    next: Option<Source>,
    inbox: Consumer<MixerMsg>,
    graveyard: Producer<Source>,
}

impl Mixer {
    pub fn new(sample_rate: u32, prefill_secs: f32, inbox: Consumer<MixerMsg>, graveyard: Producer<Source>) -> Self {
        let rate = sample_rate as f32;
        Self {
            prefill: (rate * prefill_secs) as usize * 2,
            crossfade_frames: rate * CROSSFADE_SECS,
            short_fade_frames: rate * SHORT_FADE_SECS,
            current: None,
            next: None,
            inbox,
            graveyard,
        }
    }

    /// True while the station the user picked is still filling its buffer.
    pub fn is_buffering(&self) -> bool {
        match (&self.next, &self.current) {
            (Some(n), _) => !n.started,
            (None, Some(c)) => !c.started && !c.finished(),
            (None, None) => false,
        }
    }

    /// Call once per audio callback, before `next_frame`.
    pub fn begin_block(&mut self) {
        while let Ok(msg) = self.inbox.pop() {
            match msg {
                MixerMsg::Play(source) => self.queue(source),
                MixerMsg::Stop => {
                    if let Some(n) = self.next.take() {
                        self.retire(n);
                    }
                    if let Some(c) = self.current.as_mut() {
                        c.fade_to(0.0, self.short_fade_frames);
                    }
                }
            }
        }

        if let Some(c) = self.current.as_mut() {
            c.update_buffering(self.prefill);
        }
        let Some(n) = self.next.as_mut() else { return };
        let was_started = n.ever_started;
        n.update_buffering(self.prefill);
        if n.ever_started && !was_started {
            // The new station is ready: crossfade.
            n.fade_to(1.0, self.crossfade_frames);
            if let Some(c) = self.current.as_mut() {
                c.fade_to(0.0, self.crossfade_frames);
            }
        } else if !n.ever_started && n.consumer.is_abandoned() {
            // The new station failed before playing: drop it and fade out the old one.
            if let Some(n) = self.next.take() {
                self.retire(n);
            }
            if let Some(c) = self.current.as_mut() {
                c.fade_to(0.0, self.short_fade_frames);
            }
        }
    }

    #[inline]
    pub fn next_frame(&mut self) -> (f32, f32) {
        let (mut l, mut r) = (0.0, 0.0);
        for s in [self.current.as_mut(), self.next.as_mut()].into_iter().flatten() {
            let (sl, sr) = s.next_frame();
            l += sl;
            r += sr;
        }
        (l, r)
    }

    /// Call once per audio callback, after the last `next_frame`.
    pub fn end_block(&mut self) {
        let current_done = self.current.as_ref().is_some_and(|c| c.faded_out() || c.finished());
        if current_done && let Some(c) = self.current.take() {
            self.retire(c);
        }
        if self.current.is_none() && self.next.as_ref().is_some_and(|n| n.ever_started) {
            self.current = self.next.take();
        }
    }

    fn queue(&mut self, mut source: Source) {
        if let Some(old) = self.next.take() {
            // Switched again before the previous pick was ready: skip it.
            self.retire(old);
        }
        let current_audible = self.current.as_ref().is_some_and(|c| c.target > 0.0 && !c.finished());
        if current_audible {
            self.next = Some(source);
        } else {
            if let Some(c) = self.current.take() {
                self.retire(c);
            }
            source.fade_to(1.0, self.short_fade_frames);
            self.current = Some(source);
        }
    }

    fn retire(&mut self, source: Source) {
        source.cancel.store(true, Ordering::Relaxed);
        // If the control thread is behind and the queue is full, dropping here is the
        // lesser evil (one deallocation in the callback).
        let _ = self.graveyard.push(source);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

    const RATE: u32 = 1_000;
    const PREFILL_SECS: f32 = 0.01; // 10 frames

    struct Feed {
        producer: Producer<f32>,
        cancel: Arc<AtomicBool>,
    }

    fn source(capacity_frames: usize) -> (Source, Feed) {
        let (producer, consumer) = RingBuffer::new(capacity_frames * 2);
        let cancel = Arc::new(AtomicBool::new(false));
        (Source::new(consumer, cancel.clone()), Feed { producer, cancel })
    }

    fn fill(feed: &mut Feed, value: f32, frames: usize) {
        for _ in 0..frames * 2 {
            let _ = feed.producer.push(value);
        }
    }

    fn mixer() -> (Mixer, Producer<MixerMsg>, Consumer<Source>) {
        let (tx, inbox) = RingBuffer::new(8);
        let (graveyard, dead) = RingBuffer::new(8);
        (Mixer::new(RATE, PREFILL_SECS, inbox, graveyard), tx, dead)
    }

    /// Renders `frames` frames in blocks of 10, returning the left channel.
    fn render(m: &mut Mixer, frames: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..frames / 10 {
            m.begin_block();
            for _ in 0..10 {
                out.push(m.next_frame().0);
            }
            m.end_block();
        }
        out
    }

    #[test]
    fn first_station_fades_in_then_plays_at_full_level() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(5_000);
        fill(&mut fa, 0.5, 3_000);
        let _ = tx.push(MixerMsg::Play(a));
        let out = render(&mut m, 1_000);
        assert!(out[0] < 0.05, "starts quiet: {}", out[0]);
        assert!((out[999] - 0.5).abs() < 1e-4, "full level: {}", out[999]);
    }

    #[test]
    fn switching_crossfades_and_retires_the_old_station() {
        let (mut m, mut tx, dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 500);

        let (b, mut fb) = source(10_000);
        fill(&mut fb, -1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(b));
        let fade = (RATE as f32 * CROSSFADE_SECS) as usize;
        let out = render(&mut m, fade + 100);

        assert!(out[0] > 0.99, "old station still at full level at the start: {}", out[0]);
        // Equal-power midpoint: both at ~0.707, opposite signs cancel to ~0.
        assert!(out[fade / 2].abs() < 0.05, "midpoint: {}", out[fade / 2]);
        assert!((out[fade + 50] + 1.0).abs() < 1e-4, "new station at full level: {}", out[fade + 50]);
        assert!(fa.cancel.load(Ordering::Relaxed), "old decoder told to stop");
        assert!(!fb.cancel.load(Ordering::Relaxed));
        assert_eq!(dead.slots(), 1, "old source handed back for freeing");
        assert!(!m.is_buffering());
    }

    #[test]
    fn old_station_keeps_playing_until_new_one_is_buffered() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 500);

        let (b, _fb) = source(10_000); // nothing buffered yet
        let _ = tx.push(MixerMsg::Play(b));
        let out = render(&mut m, 500);
        assert!(out.iter().all(|s| (s - 1.0).abs() < 1e-4));
        assert!(m.is_buffering());
    }

    #[test]
    fn failed_switch_fades_out_the_old_station() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 500);

        let (b, fb) = source(10_000);
        let _ = tx.push(MixerMsg::Play(b));
        render(&mut m, 100);
        drop(fb); // decoder gave up before producing anything
        let out = render(&mut m, 500);
        assert_eq!(*out.last().unwrap(), 0.0);
        assert!(fa.cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn stop_fades_out() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 500);
        let _ = tx.push(MixerMsg::Stop);
        let out = render(&mut m, 500);
        assert!(out[0] > 0.9, "no hard cut: {}", out[0]);
        assert_eq!(*out.last().unwrap(), 0.0);
        assert!(fa.cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn rapid_switching_skips_stations_that_never_got_ready() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 500);
        let (b, fb) = source(10_000);
        let _ = tx.push(MixerMsg::Play(b));
        render(&mut m, 10);
        let (c, mut fc) = source(10_000);
        fill(&mut fc, -1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(c));
        let out = render(&mut m, (RATE as f32 * CROSSFADE_SECS) as usize + 100);
        assert!(fb.cancel.load(Ordering::Relaxed), "skipped station's decoder stopped");
        assert!((out.last().unwrap() + 1.0).abs() < 1e-4);
    }
}
