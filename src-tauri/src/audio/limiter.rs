//! Look-ahead peak limiter at the very end of the chain (after the volume).
//!
//! Delays the audio by 5 ms and ramps the gain down ahead of any peak that would pass the ceiling,
//! so a boosted station never clips. Audio below the ceiling passes through untouched, which at
//! ordinary volume settings is always. Runs in the cpal callback: everything is allocated up front.

/// -1 dBFS, the headroom EBU R128 asks for (the DAC's reconstruction can overshoot the samples).
const CEILING: f32 = 0.891_250_9;
const LOOKAHEAD_SECS: f32 = 0.005;
const RELEASE_SECS: f32 = 0.15;

pub struct Limiter {
    enabled: bool,
    /// Audio waiting for its gain; `pos` is the oldest frame.
    delay: Vec<(f32, f32)>,
    /// Gains being averaged, in step with `delay`.
    gains: Vec<f32>,
    pos: usize,
    gain_sum: f64,
    /// Sliding minimum of the gains the peaks need: a ring of (frame number, gain), ascending gains.
    minima: Vec<(u64, f32)>,
    head: usize,
    len: usize,
    frame: u64,
    /// Current gain before averaging.
    held: f32,
    release: f32,
    /// Frames in a row that `held` has been 1: after a full window nothing is being limited.
    idle_frames: usize,
}

impl Limiter {
    pub fn new(sample_rate: u32) -> Self {
        let size = ((sample_rate as f32 * LOOKAHEAD_SECS) as usize).max(1);
        Self {
            enabled: false,
            delay: vec![(0.0, 0.0); size],
            gains: vec![1.0; size],
            pos: 0,
            gain_sum: size as f64,
            minima: vec![(0, 1.0); size + 1],
            head: 0,
            len: 0,
            frame: 0,
            held: 1.0,
            release: 1.0 - (-1.0 / (RELEASE_SECS * sample_rate.max(1) as f32)).exp(),
            idle_frames: size,
        }
    }

    /// Off, the audio is only delayed (the delay stays, so switching makes no click).
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Smallest gain needed by this frame and the ones still in the delay line.
    fn window_min(&mut self, needed: f32) -> f32 {
        let capacity = self.minima.len();
        while self.len > 0 && self.minima[(self.head + self.len - 1) % capacity].1 >= needed {
            self.len -= 1;
        }
        if self.len > 0 && self.minima[self.head].0 + (capacity as u64) <= self.frame {
            self.head = (self.head + 1) % capacity;
            self.len -= 1;
        }
        self.minima[(self.head + self.len) % capacity] = (self.frame, needed);
        self.len += 1;
        self.frame += 1;
        self.minima[self.head].1
    }

    #[inline]
    pub fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        let size = self.delay.len();
        let peak = left.abs().max(right.abs());
        let needed = if self.enabled && peak > CEILING { CEILING / peak } else { 1.0 };
        let min = self.window_min(needed);
        // Down at once (the averaging below makes it a ramp), up slowly.
        self.held = if min <= self.held { min } else { self.held + (min - self.held) * self.release };
        if self.held > 0.999 {
            self.held = 1.0;
            self.idle_frames = (self.idle_frames + 1).min(size);
        } else {
            self.idle_frames = 0;
        }

        self.gain_sum += f64::from(self.held) - f64::from(self.gains[self.pos]);
        self.gains[self.pos] = self.held;
        let (l, r) = std::mem::replace(&mut self.delay[self.pos], (left, right));
        self.pos = (self.pos + 1) % size;
        if self.idle_frames == size {
            // Also clears rounding errors out of the running sum.
            self.gain_sum = size as f64;
            return (l, r);
        }
        let gain = (self.gain_sum / size as f64) as f32;
        (l * gain, r * gain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;
    const DELAY: usize = 240;

    fn limiter() -> Limiter {
        let mut l = Limiter::new(RATE);
        l.set_enabled(true);
        l
    }

    fn sine(i: usize, hz: f32) -> f32 {
        (2.0 * std::f32::consts::PI * hz * i as f32 / RATE as f32).sin()
    }

    #[test]
    fn below_the_ceiling_audio_is_only_delayed() {
        let mut l = limiter();
        let input: Vec<f32> = (0..5_000).map(|i| sine(i, 440.0) * 0.89).collect();
        let out: Vec<f32> = input.iter().map(|&x| l.process_frame(x, -x).0).collect();
        assert!(out[DELAY..] == input[..input.len() - DELAY]);
    }

    #[test]
    fn nothing_passes_the_ceiling_and_the_gain_recovers() {
        let mut l = limiter();
        // Bursts of up to +12 dB over full scale, with single-sample spikes in between.
        let input: Vec<f32> = (0..RATE as usize * 3)
            .map(|i| {
                let burst = if i % 9_000 < 700 && i < RATE as usize * 2 { 4.0 } else { 0.5 };
                let spike = if i % 7_001 == 0 && i < RATE as usize * 2 { 3.0 } else { 0.0 };
                sine(i, 97.0) * burst + spike
            })
            .collect();
        let out: Vec<f32> = input.iter().map(|&x| l.process_frame(x, x * 0.5).0).collect();
        let peak = out.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
        assert!(peak <= CEILING + 1e-5, "peak {peak}");
        let tail = out.len() - 1_000;
        assert!(out[tail..] == input[tail - DELAY..input.len() - DELAY], "back to untouched");
    }

    #[test]
    fn gain_ramps_into_a_peak_without_a_step() {
        let mut l = limiter();
        // A constant level jumping to twice full scale: the output may only move gradually.
        let out: Vec<f32> = (0..3_000).map(|i| l.process_frame(if i < 1_000 { 0.8 } else { 2.0 }, 0.0).0).collect();
        let before_jump = &out[1_000..1_000 + DELAY];
        for w in before_jump.windows(2) {
            assert!((w[1] - w[0]).abs() < 0.004, "step from {} to {}", w[0], w[1]);
        }
    }

    #[test]
    fn disabled_changes_nothing() {
        let mut l = Limiter::new(RATE);
        let out: Vec<f32> = (0..1_000).map(|i| l.process_frame(sine(i, 440.0) * 3.0, 0.0).0).collect();
        assert_eq!(out[DELAY + 100], sine(100, 440.0) * 3.0);
    }
}
