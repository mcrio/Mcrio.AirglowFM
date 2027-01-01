//! Volume normalization: how loud a station is, and the gain that brings it to a common level.
//!
//! Each decoder thread runs its station's audio through a `LoudnessMeter` (ITU-R BS.1770 / EBU R128:
//! K-weighting, 400 ms blocks every 100 ms, absolute and relative gates), averaged over the last
//! three minutes. It publishes a target gain that the mixer glides to (`GainGlide`), so stations are
//! level *before* they are crossfaded. The long window is deliberate: it evens out the difference
//! between stations and leaves the dynamics within a programme alone.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use biquad::{Biquad, Coefficients, DirectForm2Transposed};

/// AES TD1008's level for streams that mix music and speech.
const TARGET_LUFS: f64 = -17.0;
const MAX_BOOST_DB: f64 = 10.0;
const MAX_CUT_DB: f64 = 15.0;

/// Blocks start every 100 ms and last four steps (400 ms).
const STEPS_PER_SEC: usize = 10;
const STEPS_PER_BLOCK: usize = 4;
const WINDOW_BLOCKS: usize = 180 * STEPS_PER_SEC;
const ABSOLUTE_GATE_LUFS: f64 = -70.0;
/// Blocks this far below the average (pauses, fade-outs) don't count: -10 LU as an energy ratio.
const RELATIVE_GATE: f64 = 0.1;

/// A remembered loudness counts as this much audio when the station is started again.
const SEED_BLOCKS: usize = 10 * STEPS_PER_SEC;
/// A measurement is worth remembering after this much audio.
const REMEMBER_AFTER_BLOCKS: usize = 10 * STEPS_PER_SEC;

fn energy_to_lufs(energy: f64) -> f64 {
    -0.691 + 10.0 * energy.log10()
}

fn lufs_to_energy(lufs: f64) -> f64 {
    10.0_f64.powf((lufs + 0.691) / 10.0)
}

/// The two K-weighting filters of BS.1770 (high shelf, then high pass) for any sample rate.
fn k_weighting(rate: f64) -> [Coefficients<f64>; 2] {
    let (f0, gain_db, q) = (1_681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (PI * f0 / rate).tan();
    let vh = 10.0_f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Coefficients {
        b0: (vh + vb * k / q + k * k) / a0,
        b1: 2.0 * (k * k - vh) / a0,
        b2: (vh - vb * k / q + k * k) / a0,
        a1: 2.0 * (k * k - 1.0) / a0,
        a2: (1.0 - k / q + k * k) / a0,
    };
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (PI * f0 / rate).tan();
    let a0 = 1.0 + k / q + k * k;
    let high_pass =
        Coefficients { b0: 1.0, b1: -2.0, b2: 1.0, a1: 2.0 * (k * k - 1.0) / a0, a2: (1.0 - k / q + k * k) / a0 };
    [shelf, high_pass]
}

/// Gated loudness of the last three minutes of interleaved stereo audio.
struct LoudnessMeter {
    /// `filters[channel][stage]`
    filters: [[DirectForm2Transposed<f64>; 2]; 2],
    step_frames: usize,
    frames: usize,
    sum: f64,
    /// Mean energy of the last four steps, oldest first.
    steps: [f64; STEPS_PER_BLOCK],
    steps_seen: usize,
    /// Energies of blocks above the absolute gate; a ring once full.
    blocks: Vec<f64>,
    next_block: usize,
}

impl LoudnessMeter {
    fn new(rate: u32) -> Self {
        let stages = k_weighting(f64::from(rate));
        Self {
            filters: std::array::from_fn(|_| stages.map(DirectForm2Transposed::<f64>::new)),
            step_frames: (rate as usize / STEPS_PER_SEC).max(1),
            frames: 0,
            sum: 0.0,
            steps: [0.0; STEPS_PER_BLOCK],
            steps_seen: 0,
            blocks: Vec::with_capacity(WINDOW_BLOCKS),
            next_block: 0,
        }
    }

    fn push_block(&mut self, energy: f64) {
        if self.blocks.len() < WINDOW_BLOCKS {
            self.blocks.push(energy);
        } else {
            self.blocks[self.next_block] = energy;
            self.next_block = (self.next_block + 1) % WINDOW_BLOCKS;
        }
    }

    /// Returns how many blocks were added to the measurement.
    fn process(&mut self, stereo: &[f32]) -> usize {
        let mut added = 0;
        for frame in stereo.chunks_exact(2) {
            for (filters, &sample) in self.filters.iter_mut().zip(frame) {
                // A corrupt frame must not poison the filters for good.
                let x = if sample.is_finite() { f64::from(sample.clamp(-4.0, 4.0)) } else { 0.0 };
                let y = filters.iter_mut().fold(x, |x, f| f.run(x));
                self.sum += y * y;
            }
            self.frames += 1;
            if self.frames < self.step_frames {
                continue;
            }
            self.steps.rotate_left(1);
            self.steps[STEPS_PER_BLOCK - 1] = self.sum / self.frames as f64;
            self.frames = 0;
            self.sum = 0.0;
            self.steps_seen += 1;
            let energy = self.steps.iter().sum::<f64>() / STEPS_PER_BLOCK as f64;
            if self.steps_seen >= STEPS_PER_BLOCK && energy > lufs_to_energy(ABSOLUTE_GATE_LUFS) {
                self.push_block(energy);
                added += 1;
            }
        }
        added
    }

    /// `None` until something above the absolute gate (not silence) was heard.
    fn lufs(&self) -> Option<f64> {
        if self.blocks.is_empty() {
            return None;
        }
        let gate = self.blocks.iter().sum::<f64>() / self.blocks.len() as f64 * RELATIVE_GATE;
        let (sum, count) =
            self.blocks.iter().filter(|e| **e > gate).fold((0.0, 0_usize), |(sum, n), e| (sum + e, n + 1));
        Some(energy_to_lufs(sum / count as f64))
    }
}

/// How loud each station was, for as long as the app runs, so going back to one starts level.
#[derive(Clone, Default)]
pub struct LoudnessMemory(Arc<Mutex<HashMap<String, f64>>>);

impl LoudnessMemory {
    fn get(&self, station_id: &str) -> Option<f64> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(station_id).copied()
    }

    fn set(&self, station_id: &str, lufs: f64) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(station_id.to_owned(), lufs);
    }
}

/// A station's target gain in dB, passed from its decoder thread to the mixer.
#[derive(Clone, Default)]
pub struct StationGain(Arc<AtomicU32>);

impl StationGain {
    pub fn set_db(&self, db: f32) {
        self.0.store(db.to_bits(), Ordering::Relaxed);
    }

    pub fn db(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// Measures one station on its decoder thread and publishes the gain it needs.
pub struct Leveler {
    meter: LoudnessMeter,
    /// Blocks of this session's own audio, not counting a remembered loudness.
    measured: usize,
    station_id: String,
    memory: LoudnessMemory,
    gain: StationGain,
}

impl Leveler {
    pub fn new(rate: u32, station_id: &str, memory: LoudnessMemory, gain: StationGain) -> Self {
        let mut leveler =
            Self { meter: LoudnessMeter::new(rate), measured: 0, station_id: station_id.to_owned(), memory, gain };
        if let Some(lufs) = leveler.memory.get(station_id) {
            for _ in 0..SEED_BLOCKS {
                leveler.meter.push_block(lufs_to_energy(lufs));
            }
            leveler.publish();
        }
        leveler
    }

    /// Call with each chunk before it goes into the ring buffer, so the gain is ready by the time
    /// the chunk plays.
    pub fn process(&mut self, stereo: &[f32]) {
        let added = self.meter.process(stereo);
        if added == 0 {
            return;
        }
        self.measured += added;
        if let Some(lufs) = self.publish()
            && self.measured >= REMEMBER_AFTER_BLOCKS
        {
            self.memory.set(&self.station_id, lufs);
        }
    }

    fn publish(&self) -> Option<f64> {
        let lufs = self.meter.lufs()?;
        // A station may start on a fade-in or a pause. Boost only as far as the measurement can be
        // trusted (1 dB per second heard), or the music after it would blare.
        let trusted = self.meter.blocks.len() as f64 / STEPS_PER_SEC as f64;
        let gain = (TARGET_LUFS - lufs).clamp(-MAX_CUT_DB, MAX_BOOST_DB.min(trusted));
        self.gain.set_db(gain as f32);
        Some(lufs)
    }
}

/// Turning down may be quick (something louder than expected is coming), turning up is gentle.
const DOWN_DB_PER_SEC: f32 = 3.0;
const UP_DB_PER_SEC: f32 = 1.0;

/// Moves a playing station's gain towards its published target. Real-time safe.
pub struct GainGlide {
    target: StationGain,
    current_db: f32,
}

impl GainGlide {
    pub fn new(target: StationGain) -> Self {
        Self { target, current_db: 0.0 }
    }

    /// Jump to the target: for a station that hasn't been heard yet.
    pub fn snap(&mut self) {
        self.current_db = self.target.db();
    }

    pub fn advance(&mut self, secs: f32) {
        let diff = self.target.db() - self.current_db;
        self.current_db += diff.clamp(-DOWN_DB_PER_SEC * secs, UP_DB_PER_SEC * secs);
    }

    pub fn db(&self) -> f32 {
        self.current_db
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn sine(secs: f32, amplitude: f32, rate: u32) -> Vec<f32> {
        (0..(secs * rate as f32) as usize)
            .flat_map(|i| {
                let s = (2.0 * PI * 997.0 * i as f64 / f64::from(rate)).sin() as f32 * amplitude;
                [s, s]
            })
            .collect()
    }

    fn amplitude(db: f32) -> f32 {
        10.0_f32.powf(db / 20.0)
    }

    fn leveler(memory: &LoudnessMemory) -> (Leveler, StationGain) {
        let gain = StationGain::default();
        (Leveler::new(RATE, "a", memory.clone(), gain.clone()), gain)
    }

    /// Feeds audio in decoder-sized chunks.
    fn feed(l: &mut Leveler, audio: &[f32]) {
        for chunk in audio.chunks(2_304) {
            l.process(chunk);
        }
    }

    /// EBU Tech 3341 case 1 and 2: a stereo 1 kHz sine at -23 (-33) dBFS reads -23 (-33) LUFS.
    #[test]
    fn meter_reads_the_ebu_reference_tones() {
        for rate in [44_100, 48_000, 96_000] {
            for level in [-23.0_f32, -33.0] {
                let mut m = LoudnessMeter::new(rate);
                m.process(&sine(5.0, amplitude(level), rate));
                let lufs = m.lufs().unwrap();
                assert!((lufs - f64::from(level)).abs() < 0.1, "{level} dBFS at {rate} Hz read {lufs}");
            }
        }
    }

    /// EBU Tech 3341 case 3: quiet passages are gated out.
    #[test]
    fn meter_ignores_quiet_passages() {
        let mut m = LoudnessMeter::new(RATE);
        for (secs, level) in [(10.0, -36.0), (60.0, -23.0), (10.0, -36.0)] {
            m.process(&sine(secs, amplitude(level), RATE));
        }
        let lufs = m.lufs().unwrap();
        assert!((lufs + 23.0).abs() < 0.1, "read {lufs}");
    }

    #[test]
    fn loud_station_is_cut_from_the_first_second() {
        let (mut l, gain) = leveler(&LoudnessMemory::default());
        feed(&mut l, &sine(0.75, amplitude(-7.0), RATE));
        assert!((gain.db() + 10.0).abs() < 0.3, "gain {}", gain.db());
    }

    #[test]
    fn quiet_station_is_boosted_as_the_measurement_grows() {
        let (mut l, gain) = leveler(&LoudnessMemory::default());
        feed(&mut l, &sine(1.0, amplitude(-25.0), RATE));
        assert!(gain.db() > 0.0 && gain.db() <= 1.0, "gain after 1 s: {}", gain.db());
        feed(&mut l, &sine(10.0, amplitude(-25.0), RATE));
        assert!((gain.db() - 8.0).abs() < 0.2, "gain after 11 s: {}", gain.db());
    }

    #[test]
    fn silence_and_bad_samples_leave_the_gain_alone() {
        let (mut l, gain) = leveler(&LoudnessMemory::default());
        feed(&mut l, &vec![0.0; RATE as usize * 4]);
        assert_eq!(gain.db(), 0.0);
        feed(&mut l, &[f32::NAN, f32::INFINITY]);
        feed(&mut l, &sine(2.0, amplitude(-12.0), RATE));
        let before = gain.db();
        assert!((before + 5.0).abs() < 0.5, "gain {before}");
        feed(&mut l, &vec![0.0; RATE as usize * 20]);
        assert!((gain.db() - before).abs() < 0.5, "silence moved the gain to {}", gain.db());
    }

    #[test]
    fn a_quiet_intro_does_not_make_the_music_blare() {
        let (mut l, gain) = leveler(&LoudnessMemory::default());
        feed(&mut l, &sine(4.0, amplitude(-40.0), RATE));
        assert!(gain.db() <= 4.1, "gain {}", gain.db());
        feed(&mut l, &sine(1.0, amplitude(-8.0), RATE));
        assert!(gain.db() < -8.0, "the intro is gated out: {}", gain.db());
    }

    #[test]
    fn a_station_heard_before_starts_at_its_gain() {
        let memory = LoudnessMemory::default();
        let (mut l, _) = leveler(&memory);
        feed(&mut l, &sine(12.0, amplitude(-25.0), RATE));
        let (_again, gain) = leveler(&memory);
        assert!((gain.db() - 8.0).abs() < 0.2, "gain {}", gain.db());
    }

    #[test]
    fn glide_is_slow_up_and_faster_down() {
        let target = StationGain::default();
        let mut g = GainGlide::new(target.clone());
        target.set_db(6.0);
        g.advance(1.0);
        assert_eq!(g.db(), UP_DB_PER_SEC);
        target.set_db(-6.0);
        g.advance(1.0);
        assert_eq!(g.db(), UP_DB_PER_SEC - DOWN_DB_PER_SEC);
        g.snap();
        assert_eq!(g.db(), -6.0);
    }
}
