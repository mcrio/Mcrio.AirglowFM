//! 5-band graphic equalizer built from RBJ peaking biquads.
//!
//! Runs inside the audio output callback, so it never allocates after construction.

use biquad::{Biquad, Coefficients, DirectForm2Transposed, Hertz, Type};
use serde::{Deserialize, Serialize};

/// Centre frequencies of the five bands, matching the design (60 Hz to 14 kHz).
pub const BAND_FREQS_HZ: [f32; BANDS] = [60.0, 230.0, 910.0, 3_600.0, 14_000.0];
pub const BANDS: usize = 5;
/// Slider range in the UI is -12..=+12 dB.
pub const MAX_GAIN_DB: f32 = 12.0;
/// Bands sit roughly two octaves apart; Q ≈ 0.9 gives smooth overlap without gaps.
const BAND_Q: f32 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqSettings {
    pub enabled: bool,
    pub gains_db: [f32; BANDS],
}

impl Default for EqSettings {
    fn default() -> Self {
        Self { enabled: true, gains_db: [0.0; BANDS] }
    }
}

impl EqSettings {
    /// Clamp gains to the supported range and replace non-finite values with 0.
    pub fn sanitized(mut self) -> Self {
        for g in &mut self.gains_db {
            *g = if g.is_finite() { g.clamp(-MAX_GAIN_DB, MAX_GAIN_DB) } else { 0.0 };
        }
        self
    }

    fn is_flat(&self) -> bool {
        self.gains_db.iter().all(|g| g.abs() < 0.01)
    }
}

const UNITY: Coefficients<f32> = Coefficients { a1: 0.0, a2: 0.0, b0: 1.0, b1: 0.0, b2: 0.0 };

/// Stereo equalizer state.
pub struct Equalizer {
    sample_rate: f32,
    /// `filters[channel][band]`
    filters: [[DirectForm2Transposed<f32>; BANDS]; 2],
    active: bool,
    /// Linear pre-gain that keeps boosted bands from clipping.
    preamp: f32,
}

impl Equalizer {
    pub fn new(sample_rate: u32, settings: &EqSettings) -> Self {
        let mut eq = Self {
            sample_rate: sample_rate as f32,
            filters: std::array::from_fn(|_| std::array::from_fn(|_| DirectForm2Transposed::<f32>::new(UNITY))),
            active: false,
            preamp: 1.0,
        };
        eq.apply(settings);
        eq
    }

    /// Recompute coefficients. Filter state is kept so changes don't click.
    pub fn apply(&mut self, settings: &EqSettings) {
        let settings = settings.sanitized();
        self.active = settings.enabled && !settings.is_flat();
        let max_boost = settings.gains_db.iter().copied().fold(0.0_f32, f32::max);
        // Half the largest boost as headroom: keeps loud boosts sane without making
        // every preset noticeably quieter.
        self.preamp = db_to_linear(-max_boost * 0.5);

        for (band, &freq) in BAND_FREQS_HZ.iter().enumerate() {
            let coeffs = band_coefficients(self.sample_rate, freq, settings.gains_db[band]);
            for channel in &mut self.filters {
                channel[band].update_coefficients(coeffs);
            }
        }
    }

    #[inline]
    pub fn process_frame(&mut self, left: f32, right: f32) -> (f32, f32) {
        if !self.active {
            return (left, right);
        }
        let mut l = left * self.preamp;
        let mut r = right * self.preamp;
        for f in &mut self.filters[0] {
            l = f.run(l);
        }
        for f in &mut self.filters[1] {
            r = f.run(r);
        }
        (l, r)
    }
}

fn band_coefficients(sample_rate: f32, freq: f32, gain_db: f32) -> Coefficients<f32> {
    // Skip bands at or above Nyquist (e.g. 14 kHz on a 22.05 kHz device) and flat bands.
    if gain_db.abs() < 0.01 || freq >= sample_rate * 0.45 {
        return UNITY;
    }
    let (Ok(fs), Ok(f0)) = (Hertz::<f32>::from_hz(sample_rate), Hertz::<f32>::from_hz(freq)) else {
        return UNITY;
    };
    Coefficients::<f32>::from_params(Type::PeakingEQ(gain_db), fs, f0, BAND_Q).unwrap_or(UNITY)
}

fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RMS gain of the EQ for a sine at `freq`, after the filters settle.
    fn gain_at(eq: &mut Equalizer, freq: f32, rate: f32) -> f32 {
        let n = (rate * 0.5) as usize;
        let (mut sum_in, mut sum_out) = (0.0_f64, 0.0_f64);
        for i in 0..n {
            let x = (2.0 * std::f32::consts::PI * freq * i as f32 / rate).sin() * 0.25;
            let (y, _) = eq.process_frame(x, x);
            if i > n / 2 {
                sum_in += (x * x) as f64;
                sum_out += (y * y) as f64;
            }
        }
        (sum_out / sum_in).sqrt() as f32
    }

    #[test]
    fn flat_is_bit_transparent() {
        let mut eq = Equalizer::new(48_000, &EqSettings::default());
        assert_eq!(eq.process_frame(0.3, -0.7), (0.3, -0.7));
    }

    #[test]
    fn disabled_is_bit_transparent() {
        let settings = EqSettings { enabled: false, gains_db: [12.0; BANDS] };
        let mut eq = Equalizer::new(48_000, &settings);
        assert_eq!(eq.process_frame(0.3, -0.7), (0.3, -0.7));
    }

    #[test]
    fn boosting_a_band_raises_its_frequency_more_than_others() {
        let rate = 44_100.0;
        let settings = EqSettings { enabled: true, gains_db: [0.0, 0.0, 9.0, 0.0, 0.0] };
        let mut eq = Equalizer::new(rate as u32, &settings);
        let boosted = gain_at(&mut eq, 910.0, rate);
        let mut eq = Equalizer::new(rate as u32, &settings);
        let far = gain_at(&mut eq, 60.0, rate);
        assert!(boosted > far * 2.0, "boosted {boosted} vs far {far}");
    }

    #[test]
    fn sanitize_clamps_and_drops_nan() {
        let s = EqSettings { enabled: true, gains_db: [40.0, -40.0, f32::NAN, 3.0, 0.0] }.sanitized();
        assert_eq!(s.gains_db, [12.0, -12.0, 0.0, 3.0, 0.0]);
    }

    #[test]
    fn band_above_nyquist_is_skipped() {
        let c = band_coefficients(22_050.0, 14_000.0, 6.0);
        assert_eq!(c.b0, 1.0);
    }
}
