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
//! Starting from silence and stopping use a shorter fade of their own (`START_STOP_FADE_SECS`).
//!
//! If `next` fails before it ever plays (its decoder gives up), `current` fades out too,
//! so the user never keeps hearing a station the UI no longer shows.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rtrb::{Consumer, Producer};

use super::loudness::{GainGlide, StationGain};

/// How long a crossfade between two stations takes.
pub const CROSSFADE_SECS: f32 = 1.0;
/// Fade-in when a station starts from silence, and fade-out on stop.
pub const START_STOP_FADE_SECS: f32 = 0.75;
/// How long switching normalization on or off takes.
const NORMALIZE_FADE_SECS: f32 = 0.25;
/// Station gains are recomputed once per this many frames (the steps are far too small to hear).
const GAIN_BLOCK_FRAMES: u32 = 32;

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
    /// Volume normalization: the station's gain in dB, and what is applied (linear).
    glide: GainGlide,
    gain: f32,
}

impl Source {
    pub fn new(consumer: Consumer<f32>, cancel: Arc<AtomicBool>, gain: StationGain) -> Self {
        Self {
            consumer,
            cancel,
            started: false,
            ever_started: false,
            level: 0.0,
            target: 0.0,
            step: 0.0,
            glide: GainGlide::new(gain),
            gain: 1.0,
        }
    }

    fn fade_to(&mut self, target: f32, frames: f32) {
        self.target = target;
        self.step = 1.0 / frames.max(1.0);
    }

    /// Fades to silence, sooner if less than `frames` is buffered: after a stop the decoder is
    /// gone, and the buffer running dry mid-fade would be a hard cut.
    fn fade_out(&mut self, frames: f32) {
        self.fade_to(0.0, frames.min((self.consumer.slots() / 2) as f32));
    }

    /// Heard right now, or only interrupted by an underrun.
    fn audible(&self) -> bool {
        self.ever_started && self.level > 0.0 && !self.finished()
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
                if !self.ever_started {
                    // The buffered audio has been measured: start at its gain.
                    self.glide.snap();
                }
                self.ever_started = true;
            }
        }
    }

    /// `mix` is how much of the normalization applies, 0 (off) to 1 (on).
    fn update_gain(&mut self, secs: f32, mix: f32) {
        if self.started {
            self.glide.advance(secs);
        }
        self.gain = 10.0_f32.powf(self.glide.db() * mix / 20.0);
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
            // Only with sound to fade in: otherwise the fade would be over before buffering is.
            if self.started {
                self.level = (self.level + self.step).min(self.target);
            }
        } else if self.level > self.target {
            self.level = (self.level - self.step).max(self.target);
        }
        // Equal-power curve: at the crossfade midpoint each side is at -3 dB.
        let w = (self.level * std::f32::consts::FRAC_PI_2).sin() * self.gain;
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
    start_stop_frames: f32,
    current: Option<Source>,
    next: Option<Source>,
    inbox: Consumer<MixerMsg>,
    graveyard: Producer<Source>,
    normalize: bool,
    /// Moves to 1 or 0 when normalization is switched on or off, over a short fade.
    normalize_mix: f32,
    gain_block_secs: f32,
    frames_to_gain: u32,
}

impl Mixer {
    pub fn new(sample_rate: u32, prefill_secs: f32, inbox: Consumer<MixerMsg>, graveyard: Producer<Source>) -> Self {
        let rate = sample_rate as f32;
        Self {
            prefill: (rate * prefill_secs) as usize * 2,
            crossfade_frames: rate * CROSSFADE_SECS,
            start_stop_frames: rate * START_STOP_FADE_SECS,
            current: None,
            next: None,
            inbox,
            graveyard,
            normalize: false,
            normalize_mix: 0.0,
            gain_block_secs: GAIN_BLOCK_FRAMES as f32 / rate,
            frames_to_gain: 0,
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

    pub fn set_normalize(&mut self, on: bool) {
        self.normalize = on;
    }

    fn update_gains(&mut self) {
        let step = self.gain_block_secs / NORMALIZE_FADE_SECS;
        let target = if self.normalize { 1.0 } else { 0.0 };
        self.normalize_mix += (target - self.normalize_mix).clamp(-step, step);
        for s in [self.current.as_mut(), self.next.as_mut()].into_iter().flatten() {
            s.update_gain(self.gain_block_secs, self.normalize_mix);
        }
    }

    /// Call once per audio callback, before `next_frame`.
    pub fn begin_block(&mut self) {
        while let Ok(msg) = self.inbox.pop() {
            match msg {
                MixerMsg::Play(source) => self.queue(source),
                MixerMsg::Stop => {
                    if let Some(n) = self.next.take_if(|n| !n.audible()) {
                        self.retire(n);
                    }
                    // Both, when stopped in the middle of a crossfade.
                    for s in [self.current.as_mut(), self.next.as_mut()].into_iter().flatten() {
                        s.fade_out(self.start_stop_frames);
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
            match self.current.as_mut().filter(|c| c.target > 0.0) {
                // The new station is ready: crossfade.
                Some(c) => {
                    n.fade_to(1.0, self.crossfade_frames);
                    c.fade_to(0.0, self.crossfade_frames);
                }
                // Started again during or after a stop's fade-out, which keeps its own pace.
                None => n.fade_to(1.0, self.start_stop_frames),
            }
        } else if !n.ever_started && n.consumer.is_abandoned() {
            // The new station failed before playing: drop it and fade out the old one.
            if let Some(n) = self.next.take() {
                self.retire(n);
            }
            if let Some(c) = self.current.as_mut() {
                if c.target > 0.0 {
                    c.fade_out(self.start_stop_frames);
                }
            }
        }
    }

    #[inline]
    pub fn next_frame(&mut self) -> (f32, f32) {
        if self.frames_to_gain == 0 {
            self.frames_to_gain = GAIN_BLOCK_FRAMES;
            self.update_gains();
        }
        self.frames_to_gain -= 1;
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
        if self.current.as_ref().is_some_and(Source::audible) {
            self.next = Some(source);
        } else {
            if let Some(c) = self.current.take() {
                self.retire(c);
            }
            source.fade_to(1.0, self.start_stop_frames);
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
        source_with_gain(capacity_frames, 0.0)
    }

    fn source_with_gain(capacity_frames: usize, db: f32) -> (Source, Feed) {
        let (producer, consumer) = RingBuffer::new(capacity_frames * 2);
        let cancel = Arc::new(AtomicBool::new(false));
        let gain = StationGain::default();
        gain.set_db(db);
        (Source::new(consumer, cancel.clone(), gain), Feed { producer, cancel })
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
        render(&mut m, 1_000);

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
        render(&mut m, 1_000);

        let (b, _fb) = source(10_000); // nothing buffered yet
        let _ = tx.push(MixerMsg::Play(b));
        let out = render(&mut m, 1_000);
        assert!(out.iter().all(|s| (s - 1.0).abs() < 1e-4));
        assert!(m.is_buffering());
    }

    #[test]
    fn failed_switch_fades_out_the_old_station() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 1_000);

        let (b, fb) = source(10_000);
        let _ = tx.push(MixerMsg::Play(b));
        render(&mut m, 100);
        drop(fb); // decoder gave up before producing anything
        let out = render(&mut m, 1_000);
        assert_eq!(*out.last().unwrap(), 0.0);
        assert!(fa.cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn stations_play_at_their_own_gain_through_a_switch() {
        let (mut m, mut tx, _dead) = mixer();
        m.set_normalize(true);
        // A loud station and one 12 dB quieter, each with the gain that makes it 0.25.
        let (a, mut fa) = source_with_gain(10_000, -12.041);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        let out = render(&mut m, 1_000);
        assert!((out[999] - 0.25).abs() < 1e-3, "loud station: {}", out[999]);

        let (b, mut fb) = source_with_gain(10_000, 6.021);
        fill(&mut fb, 0.125, 9_000);
        let _ = tx.push(MixerMsg::Play(b));
        let fade = (RATE as f32 * CROSSFADE_SECS) as usize;
        let out = render(&mut m, fade + 200);
        // Equal-power fade of two equal levels: between 1 and 1.42 times the level, never a jump.
        assert!(out.iter().all(|s| (0.245..0.36).contains(s)), "{out:?}");
        assert!((out[fade + 150] - 0.25).abs() < 1e-3, "quiet station: {}", out[fade + 150]);
    }

    #[test]
    fn switching_normalization_fades_between_raw_and_levelled() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source_with_gain(10_000, -12.041);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        assert_eq!(render(&mut m, 1_000)[999], 1.0, "off: untouched");
        m.set_normalize(true);
        let out = render(&mut m, 1_000);
        assert!(out[0] > 0.7, "no jump: {}", out[0]);
        assert!((out[999] - 0.25).abs() < 1e-3);
        m.set_normalize(false);
        assert_eq!(render(&mut m, 1_000)[999], 1.0);
    }

    #[test]
    fn stop_fades_out() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 1_000);
        let _ = tx.push(MixerMsg::Stop);
        let out = render(&mut m, 1_000);
        assert!(out[0] > 0.9, "no hard cut: {}", out[0]);
        assert_eq!(*out.last().unwrap(), 0.0);
        assert!(fa.cancel.load(Ordering::Relaxed));
    }

    #[test]
    fn first_station_fades_in_after_buffering_not_during_it() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(5_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 2_000); // connecting takes longer than the fade
        fill(&mut fa, 1.0, 3_000);
        let out = render(&mut m, 1_000);
        assert!(out[0] < 0.05, "starts quiet: {}", out[0]);
        assert!((0.6..0.8).contains(&out[375]), "halfway: {}", out[375]);
        assert!((out[999] - 1.0).abs() < 1e-4);
    }

    /// The largest step between two neighbouring samples; a hard cut shows up as a big one.
    fn largest_jump(out: &[f32]) -> f32 {
        out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn stop_during_a_crossfade_fades_both_stations() {
        let (mut m, mut tx, dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 1_000);
        let (b, mut fb) = source(10_000);
        fill(&mut fb, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(b));
        let mut out = render(&mut m, 500);
        let _ = tx.push(MixerMsg::Stop);
        out.extend(render(&mut m, 1_000));
        assert!(largest_jump(&out) < 0.02, "no hard cut: {}", largest_jump(&out));
        assert_eq!(*out.last().unwrap(), 0.0);
        assert_eq!(dead.slots(), 2);
    }

    #[test]
    fn stop_with_little_buffered_still_fades_to_silence() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 1_200);
        let _ = tx.push(MixerMsg::Play(a));
        let mut out = render(&mut m, 1_000);
        let _ = tx.push(MixerMsg::Stop);
        drop(fa); // the decoder exits, 200 frames are left
        out.extend(render(&mut m, 500));
        assert!(largest_jump(&out) < 0.02, "no hard cut: {}", largest_jump(&out));
        assert_eq!(*out.last().unwrap(), 0.0);
    }

    #[test]
    fn play_during_the_stop_fade_lets_it_finish() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        let mut out = render(&mut m, 1_000);
        let _ = tx.push(MixerMsg::Stop);
        out.extend(render(&mut m, 200));
        let (b, mut fb) = source(10_000);
        let _ = tx.push(MixerMsg::Play(b));
        out.extend(render(&mut m, 1_000));
        assert_eq!(*out.last().unwrap(), 0.0, "the old station is gone");
        assert!(m.is_buffering());
        fill(&mut fb, 1.0, 9_000);
        out.extend(render(&mut m, 1_000));
        assert!(largest_jump(&out) < 0.02, "no hard cut: {}", largest_jump(&out));
        assert!((out.last().unwrap() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn rapid_switching_skips_stations_that_never_got_ready() {
        let (mut m, mut tx, _dead) = mixer();
        let (a, mut fa) = source(10_000);
        fill(&mut fa, 1.0, 9_000);
        let _ = tx.push(MixerMsg::Play(a));
        render(&mut m, 1_000);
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
