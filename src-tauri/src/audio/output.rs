//! Audio output through cpal.
//!
//! One output stream stays open while the app runs. Each station's decoder thread writes
//! interleaved **stereo f32** at the device's sample rate into its own ring buffer; the
//! `Mixer` in the cpal callback plays one of them, or crossfades between two, each at its own
//! normalization gain. The mixed signal then goes through the equalizer, volume and limiter, into whatever sample format and channel
//! count the device wants.
//! The callback never locks (it only `try_lock`s for EQ updates) and never allocates.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};

use super::eq::{EqSettings, Equalizer};
use super::limiter::Limiter;
use super::mixer::{Mixer, MixerMsg, Source};

/// Seconds of audio buffered before playback starts (and after an underrun).
pub const PREFILL_SECS: f32 = 0.75;
/// Total ring buffer length in seconds.
pub const BUFFER_SECS: f32 = 3.0;

/// Settings shared between the UI commands and the audio callback.
pub struct SharedControls {
    /// Volume 0.0..=1.0 as f32 bits (slider position, not gain).
    volume: AtomicU32,
    muted: AtomicBool,
    /// The sleep timer's fade-out as a gain, f32 bits: 1 unless it is about to stop the radio.
    sleep_fade: AtomicU32,
    /// Volume normalization (and its limiter) on.
    normalize: AtomicBool,
    eq: Mutex<EqSettings>,
    eq_version: AtomicU64,
    /// True while the selected station is filling its buffer.
    buffering: AtomicBool,
}

impl SharedControls {
    pub fn new(volume: f32, eq: EqSettings) -> Self {
        Self {
            volume: AtomicU32::new(volume.clamp(0.0, 1.0).to_bits()),
            muted: AtomicBool::new(false),
            sleep_fade: AtomicU32::new(1.0_f32.to_bits()),
            normalize: AtomicBool::new(false),
            eq: Mutex::new(eq.sanitized()),
            eq_version: AtomicU64::new(1),
            buffering: AtomicBool::new(false),
        }
    }

    pub fn set_volume(&self, v: f32) {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        self.volume.store(v.to_bits(), Ordering::Relaxed);
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    pub fn set_sleep_fade(&self, level: f32) {
        self.sleep_fade.store(level.to_bits(), Ordering::Relaxed);
    }

    pub fn sleep_fade(&self) -> f32 {
        f32::from_bits(self.sleep_fade.load(Ordering::Relaxed))
    }

    pub fn set_normalize(&self, on: bool) {
        self.normalize.store(on, Ordering::Relaxed);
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

/// The output device's format. Sources are always stereo at `sample_rate`.
#[derive(Clone, Copy, Debug)]
pub struct DeviceFormat {
    pub sample_rate: u32,
}

/// Queues between the control thread and the mixer in the audio callback.
pub struct MixerLink {
    /// Play/stop messages for the mixer.
    pub inbox: Producer<MixerMsg>,
    /// Sources the mixer has retired; drop them on the control thread.
    pub graveyard: Consumer<Source>,
}

/// Whether an error means the stream is dead. After the others it keeps playing by itself, and
/// reopening it would only interrupt the station.
pub fn needs_reopen(kind: ErrorKind) -> bool {
    !matches!(kind, ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged)
}

/// Opens the default output device and starts a stream that plays the mixer.
/// The returned `cpal::Stream` must be kept alive (and on the thread that created it,
/// since it is not `Send` on every platform).
pub fn open_default_output(
    controls: Arc<SharedControls>,
    on_error: impl Fn(cpal::Error) + Send + 'static,
) -> Result<(cpal::Stream, DeviceFormat, MixerLink), String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("No audio output device found")?;
    let supported = device.default_output_config().map_err(|e| format!("Can't read the audio device's format: {e}"))?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let format = DeviceFormat { sample_rate: config.sample_rate };

    let (inbox, mixer_inbox) = RingBuffer::new(16);
    let (mixer_graveyard, graveyard) = RingBuffer::new(16);
    let mixer = Mixer::new(config.sample_rate, PREFILL_SECS, mixer_inbox, mixer_graveyard);

    macro_rules! build {
        ($t:ty) => {
            build_stream::<$t>(&device, config, mixer, controls, on_error)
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
    Ok((stream, format, MixerLink { inbox, graveyard }))
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut mixer: Mixer,
    controls: Arc<SharedControls>,
    on_error: impl Fn(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let mut eq = Equalizer::new(config.sample_rate, &controls.eq());
    let mut eq_version = controls.eq_version.load(Ordering::Acquire);
    let mut limiter = Limiter::new(config.sample_rate);
    let mut gain = 0.0_f32;
    // ~5 ms smoothing for volume changes, so dragging the slider doesn't crackle.
    let smoothing = 1.0 - (-1.0 / (0.005 * config.sample_rate as f32)).exp();
    // The sleep fade arrives in 250 ms steps, so it is smoothed over about as long.
    let mut sleep_gain = 1.0_f32;
    let sleep_smoothing = 1.0 - (-1.0 / (0.15 * config.sample_rate as f32)).exp();

    let data_callback = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        let version = controls.eq_version.load(Ordering::Acquire);
        if version != eq_version
            && let Ok(settings) = controls.eq.try_lock()
        {
            eq.set_target(&settings);
            eq_version = version;
        }
        let target = controls.target_gain();
        let sleep_target = controls.sleep_fade();

        let normalize = controls.normalize.load(Ordering::Relaxed);
        mixer.set_normalize(normalize);
        limiter.set_enabled(normalize);

        mixer.begin_block();
        for frame in data.chunks_mut(channels) {
            let (l, r) = mixer.next_frame();
            let (l, r) = eq.process_frame(l, r);
            gain += (target - gain) * smoothing;
            sleep_gain += (sleep_target - sleep_gain) * sleep_smoothing;
            let level = gain * sleep_gain;
            let (l, r) = limiter.process_frame(l * level, r * level);
            let (l, r) = (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0));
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
        mixer.end_block();
        controls.buffering.store(mixer.is_buffering(), Ordering::Relaxed);
    };

    device
        .build_output_stream::<T, _, _>(config, data_callback, on_error, None)
        .map_err(|e| format!("Can't open audio output: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_errors_that_end_the_stream_reopen_it() {
        for kind in [ErrorKind::Xrun, ErrorKind::RealtimeDenied, ErrorKind::DeviceChanged] {
            assert!(!needs_reopen(kind), "{kind:?}");
        }
        for kind in [ErrorKind::DeviceNotAvailable, ErrorKind::StreamInvalidated, ErrorKind::BackendError] {
            assert!(needs_reopen(kind), "{kind:?}");
        }
    }
}
