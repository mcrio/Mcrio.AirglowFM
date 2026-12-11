//! Converts interleaved stereo f32 from the stream's sample rate to the device's.

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

const CHUNK_FRAMES: usize = 1024;
const CHANNELS: usize = 2;

pub struct StereoResampler {
    /// `None` when input and output rates match (pass-through).
    inner: Option<Fft<f32>>,
    pending: Vec<f32>,
    from_rate: u32,
}

impl StereoResampler {
    pub fn new(from_rate: u32, to_rate: u32) -> Result<Self, String> {
        let inner = if from_rate == to_rate {
            None
        } else {
            Some(
                Fft::<f32>::new(from_rate as usize, to_rate as usize, CHUNK_FRAMES, CHANNELS, FixedSync::Input)
                    .map_err(|e| format!("Can't set up resampling {from_rate} → {to_rate} Hz: {e}"))?,
            )
        };
        Ok(Self { inner, pending: Vec::with_capacity(CHUNK_FRAMES * CHANNELS * 2), from_rate })
    }

    pub fn input_rate(&self) -> u32 {
        self.from_rate
    }

    /// Feeds interleaved stereo samples and appends whatever output is ready to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<(), String> {
        let Some(resampler) = self.inner.as_mut() else {
            out.extend_from_slice(input);
            return Ok(());
        };
        self.pending.extend_from_slice(input);
        let mut consumed = 0;
        loop {
            let need = resampler.input_frames_next() * CHANNELS;
            if self.pending.len() - consumed < need {
                break;
            }
            let chunk = &self.pending[consumed..consumed + need];
            let adapter = InterleavedSlice::new(chunk, CHANNELS, need / CHANNELS).map_err(|e| e.to_string())?;
            let result = resampler.process(&adapter, None).map_err(|e| e.to_string())?;
            out.extend_from_slice(&result.take_data());
            consumed += need;
        }
        self.pending.drain(..consumed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passthrough_when_rates_match() {
        let mut r = StereoResampler::new(48_000, 48_000).unwrap();
        let mut out = Vec::new();
        r.process(&[0.1, 0.2, 0.3, 0.4], &mut out).unwrap();
        assert_eq!(out, vec![0.1, 0.2, 0.3, 0.4]);
    }

    #[test]
    fn output_length_follows_ratio() {
        let mut r = StereoResampler::new(44_100, 48_000).unwrap();
        let input = vec![0.0_f32; 44_100 * 2];
        let mut out = Vec::new();
        r.process(&input, &mut out).unwrap();
        let frames = out.len() / 2;
        // Up to one chunk stays pending inside the resampler.
        assert!((46_500..=48_000).contains(&frames), "got {frames} frames");
        assert_eq!(out.len() % 2, 0);
    }
}
