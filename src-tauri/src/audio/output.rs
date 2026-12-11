//! Audio output through cpal.
//!
//! The decoder thread writes interleaved **stereo f32** at the device's sample rate into a
//! lock-free ring buffer. The cpal callback reads from it, runs the equalizer, applies volume
//! and writes to the device in whatever sample format and channel count it wants.
//! The callback never locks (it only `try_lock`s for EQ updates) and never allocates.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use rtrb::Consumer;

use super::eq::{EqSettings, Equalizer};

/// Seconds of audio buffered before playback starts (and after an underrun).
pub const PREFILL_SECS: f32 = 0.75;
/// Total ring buffer length in seconds.
pub const BUFFER_SECS: f32 = 3.0;

/// Settings shared between the UI commands and the audio callback.
pub struct SharedControls {
    /// Volume 0.0..=1.0 as f32 bits (slider position, not gain).
    volume: AtomicU32,
    muted: AtomicBool,
    eq: Mutex<EqSettings>,
    eq_version: AtomicU64,
    /// True while the callback is waiting for the buffer to fill.
    buffering: AtomicBool,
}

impl SharedControls {
    pub fn new(volume: f32, eq: EqSettings) -> Self {
        Self {
            volume: AtomicU32::new(volume.clamp(0.0, 1.0).to_bits()),
            muted: AtomicBool::new(false),
            eq: Mutex::new(eq.sanitized()),
            eq_version: AtomicU64::new(1),
            buffering: AtomicBool::new(true),
        }
    }

    pub fn set_volume(&self, v: f32) {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        self.volume.store(v.to_bits(), Ordering::Relaxed);
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    pub fn set_eq(&self, settings: EqSettings) {
        *self.eq.lock().unwrap_or_else(|e| e.into_inner()) = settings.sanitized();
        self.eq_version.fetch_add(1, Ordering::Release);
    }

    pub fn eq(&self) -> EqSettings {
        *self.eq.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_buffering(&self) -> bool {
        self.buffering.load(Ordering::Relaxed)
    }

    /// Target linear gain. The slider is squared so it feels even across its range.
    fn target_gain(&self) -> f32 {
        if self.muted.load(Ordering::Relaxed) {
            return 0.0;
        }
        let v = f32::from_bits(self.volume.load(Ordering::Relaxed));
        v * v
    }
}

/// The output device's format. The ring buffer is always stereo at `sample_rate`.
#[derive(Clone, Copy, Debug)]
pub struct DeviceFormat {
    pub sample_rate: u32,
}

/// Opens the default output device and starts a stream that plays from `consumer`.
/// The returned `cpal::Stream` must be kept alive (and on the thread that created it,
/// since it is not `Send` on every platform).
pub fn open_default_output(
    controls: Arc<SharedControls>,
    make_consumer: impl FnOnce(DeviceFormat) -> Consumer<f32>,
    on_error: impl Fn(String) + Send + 'static,
) -> Result<(cpal::Stream, DeviceFormat), String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("No audio output device found")?;
    let supported = device.default_output_config().map_err(|e| format!("Can't read the audio device's format: {e}"))?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let format = DeviceFormat { sample_rate: config.sample_rate };
    let consumer = make_consumer(format);

    macro_rules! build {
        ($t:ty) => {
            build_stream::<$t>(&device, config, consumer, controls, on_error)
        };
    }
    let stream = match sample_format {
        SampleFormat::F32 => build!(f32),
        SampleFormat::F64 => build!(f64),
        SampleFormat::I16 => build!(i16),
        SampleFormat::I32 => build!(i32),
        SampleFormat::U16 => build!(u16),
        SampleFormat::U32 => build!(u32),
        SampleFormat::I8 => build!(i8),
        SampleFormat::U8 => build!(u8),
        other => return Err(format!("Unsupported audio device format: {other}")),
    }?;
    stream.play().map_err(|e| format!("Can't start audio output: {e}"))?;
    Ok((stream, format))
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut consumer: Consumer<f32>,
    controls: Arc<SharedControls>,
    on_error: impl Fn(String) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let prefill = (config.sample_rate as f32 * PREFILL_SECS) as usize * 2;
    let mut eq = Equalizer::new(config.sample_rate, &controls.eq());
    let mut eq_version = controls.eq_version.load(Ordering::Acquire);
    let mut started = false;
    let mut gain = 0.0_f32;
    // ~5 ms smoothing for volume changes, so dragging the slider doesn't crackle.
    let smoothing = 1.0 - (-1.0 / (0.005 * config.sample_rate as f32)).exp();

    let data_callback = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        let version = controls.eq_version.load(Ordering::Acquire);
        if version != eq_version {
            if let Ok(settings) = controls.eq.try_lock() {
                eq.apply(&settings);
                eq_version = version;
            }
        }
        let target = controls.target_gain();

        if !started && consumer.slots() >= prefill {
            started = true;
            controls.buffering.store(false, Ordering::Relaxed);
        }

        for frame in data.chunks_mut(channels) {
            let (l, r) = if started && consumer.slots() >= 2 {
                let l = consumer.pop().unwrap_or(0.0);
                let r = consumer.pop().unwrap_or(0.0);
                (l, r)
            } else {
                if started {
                    // Underrun: wait for the buffer to refill before resuming.
                    started = false;
                    controls.buffering.store(true, Ordering::Relaxed);
                }
                (0.0, 0.0)
            };
            let (l, r) = eq.process_frame(l, r);
            gain += (target - gain) * smoothing;
            let l = (l * gain).clamp(-1.0, 1.0);
            let r = (r * gain).clamp(-1.0, 1.0);
            match frame.len() {
                1 => frame[0] = T::from_sample((l + r) * 0.5),
                _ => {
                    frame[0] = T::from_sample(l);
                    frame[1] = T::from_sample(r);
                    for s in &mut frame[2..] {
                        *s = T::from_sample(0.0f32);
                    }
                }
            }
        }
    };

    device
        .build_output_stream::<T, _, _>(config, data_callback, move |e| on_error(e.to_string()), None)
        .map_err(|e| format!("Can't open audio output: {e}"))
}
