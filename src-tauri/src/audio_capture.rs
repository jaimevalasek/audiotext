//! Microphone capture.
//!
//! The recording runs on a dedicated thread because `cpal::Stream` is not
//! `Send` and WASAPI wants its own COM apartment. The async side keeps only a
//! handle: a stop flag plus the join handle that yields the captured audio.
//!
//! Nothing here writes to the library. Audio stays in memory until the flow
//! materialises a WAV for the STT sidecar, and that file lives in the managed
//! temporary directory only.

use crate::error::{AppError, AppResult, ErrorCode};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Whisper expects 16 kHz mono. Resampling once here keeps the sidecar
/// invocation free of format negotiation.
pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Below this peak amplitude the capture carries no usable speech. Reporting it
/// as silence is more honest than handing the model noise and showing whatever
/// it hallucinates.
const SILENCE_PEAK_THRESHOLD: f32 = 0.004;

/// How often the UI receives a level sample. 100 ms is enough for the waveform
/// to read as live without flooding the event bus.
const LEVEL_INTERVAL: Duration = Duration::from_millis(100);

pub type LevelSink = Box<dyn Fn(LevelSample) + Send + 'static>;

#[derive(Debug, Clone, Copy)]
pub struct LevelSample {
    pub elapsed_ms: u64,
    /// Normalised 0..1 RMS of the window.
    pub level: f32,
}

#[derive(Debug)]
pub struct CapturedAudio {
    /// Mono, 16 kHz, f32 in -1..1.
    pub samples: Vec<f32>,
    pub duration_ms: u64,
    pub peak: f32,
}

impl CapturedAudio {
    pub fn is_silent(&self) -> bool {
        self.peak < SILENCE_PEAK_THRESHOLD
    }

    /// Writes a 16-bit PCM WAV the STT sidecar can read directly.
    pub fn write_wav(&self, path: &std::path::Path) -> AppResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: TARGET_SAMPLE_RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).map_err(wav_error)?;
        for sample in &self.samples {
            let clamped = sample.clamp(-1.0, 1.0);
            let value = (clamped * i16::MAX as f32) as i16;
            writer.write_sample(value).map_err(wav_error)?;
        }
        writer.finalize().map_err(wav_error)?;
        Ok(())
    }
}

fn wav_error(error: hound::Error) -> AppError {
    tracing::error!(target: "audio", error = %error, "wav materialisation failed");
    AppError::new(ErrorCode::StorageWriteFailed)
}

pub struct CaptureHandle {
    stop: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
    /// Live RMS as `f32` bits, written by the recording thread. Reading it is
    /// lock-free, which lets the coordinator project a level into its snapshot
    /// without the audio thread ever touching an async mutex.
    level: Arc<AtomicU32>,
    /// `None` once the thread has been joined. `Drop` uses this to guarantee no
    /// microphone survives a handle that was dropped instead of finished.
    join: Option<JoinHandle<AppResult<CapturedAudio>>>,
    device_name: String,
    started_at: Instant,
    max_duration: Duration,
}

impl CaptureHandle {
    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn elapsed(&self) -> Duration {
        self.started_at.elapsed().min(self.max_duration)
    }

    /// Last level window the recording thread published, normalised 0..1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    /// True once the recording thread hit the declared ceiling on its own. The
    /// coordinator polls this so the five-minute limit ends the capture safely
    /// instead of recording past it.
    pub fn reached_limit(&self) -> bool {
        self.started_at.elapsed() >= self.max_duration
    }

    pub fn device_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    /// Signals the thread and waits for the captured audio.
    pub fn finish(mut self) -> AppResult<CapturedAudio> {
        self.stop.store(true, Ordering::Relaxed);
        let Some(join) = self.join.take() else {
            return Err(AppError::new(ErrorCode::Internal));
        };
        match join.join() {
            Ok(result) => result,
            Err(_) => {
                tracing::error!(target: "audio", "capture thread panicked");
                Err(AppError::new(ErrorCode::Internal))
            }
        }
    }

    /// Stops and drops the buffer without producing anything.
    pub fn abort(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// A handle that is dropped without `finish`/`abort` — a lost race, an early
/// `?`, a panic unwinding past it — must still close the microphone. Without
/// this the thread would keep recording, unreferenced and invisible, until the
/// five-minute ceiling (AC-AAT-capture-01).
impl Drop for CaptureHandle {
    fn drop(&mut self) {
        let Some(join) = self.join.take() else {
            return;
        };
        tracing::warn!(target: "audio", "capture handle dropped while live; stopping the device");
        self.stop.store(true, Ordering::Relaxed);
        let _ = join.join();
    }
}

/// Starts a toggle recording. Returns only after the device is open, so the UI
/// never shows "Recording" for a microphone that was never acquired.
pub fn start(max_duration: Duration, on_level: LevelSink) -> AppResult<CaptureHandle> {
    let stop = Arc::new(AtomicBool::new(false));
    let lost = Arc::new(AtomicBool::new(false));
    let level = Arc::new(AtomicU32::new(0));
    let (ready_tx, ready_rx) = mpsc::channel::<AppResult<String>>();

    let thread_stop = Arc::clone(&stop);
    let thread_lost = Arc::clone(&lost);
    let thread_level = Arc::clone(&level);
    let started_at = Instant::now();

    let join = std::thread::Builder::new()
        .name("audiotext-capture".to_string())
        .spawn(move || {
            record(
                max_duration,
                thread_stop,
                thread_lost,
                thread_level,
                on_level,
                ready_tx,
            )
        })
        .map_err(|error| {
            tracing::error!(target: "audio", error = %error, "could not spawn capture thread");
            AppError::new(ErrorCode::Internal)
        })?;

    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(device_name)) => Ok(CaptureHandle {
            stop,
            lost,
            level,
            join: Some(join),
            device_name,
            started_at,
            max_duration,
        }),
        Ok(Err(error)) => {
            let _ = join.join();
            Err(error)
        }
        Err(_) => {
            // The thread has not reached its own `stop` check yet — it is still
            // inside `default_input_config`, `build_stream` or `play`, none of
            // which can be interrupted. Joining here would turn the five-second
            // timeout into an unbounded wait, so the flag is raised and the
            // thread is detached instead: `join` goes out of scope here without
            // being waited on, and the thread sees the flag and exits the moment
            // the driver call returns, closing the stream with it.
            stop.store(true, Ordering::Relaxed);
            Err(AppError::new(ErrorCode::MicrophoneUnavailable))
        }
    }
}

fn record(
    max_duration: Duration,
    stop: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
    level_out: Arc<AtomicU32>,
    on_level: LevelSink,
    ready: mpsc::Sender<AppResult<String>>,
) -> AppResult<CapturedAudio> {
    let host = cpal::default_host();
    let Some(device) = host.default_input_device() else {
        let _ = ready.send(Err(AppError::new(ErrorCode::MicrophoneUnavailable)));
        return Err(AppError::new(ErrorCode::MicrophoneUnavailable));
    };

    let device_name = device
        .name()
        .unwrap_or_else(|_| "Microfone padrão".to_string());

    let config = match device.default_input_config() {
        Ok(config) => config,
        Err(error) => {
            // Windows reports a denied microphone as a device/config failure at
            // this point rather than a distinct permission error.
            tracing::warn!(target: "audio", error = %error, "input config unavailable");
            let mapped = AppError::new(ErrorCode::MicrophonePermissionDenied);
            let _ = ready.send(Err(mapped.clone()));
            return Err(mapped);
        }
    };

    let source_rate = config.sample_rate().0;
    let channels = config.channels() as usize;
    let buffer: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(
        (source_rate as usize) * channels * 8,
    )));
    let peak = Arc::new(Mutex::new(0.0_f32));

    let stream = match build_stream(
        &device,
        &config,
        channels,
        Arc::clone(&buffer),
        Arc::clone(&peak),
        Arc::clone(&lost),
    ) {
        Ok(stream) => stream,
        Err(error) => {
            let _ = ready.send(Err(error.clone()));
            return Err(error);
        }
    };

    if let Err(error) = stream.play() {
        tracing::warn!(target: "audio", error = %error, "input stream refused to start");
        let mapped = AppError::new(ErrorCode::MicrophoneUnavailable);
        let _ = ready.send(Err(mapped.clone()));
        return Err(mapped);
    }

    let _ = ready.send(Ok(device_name));

    let started = Instant::now();
    let mut last_level = Instant::now();
    let mut level_cursor = 0usize;

    while !stop.load(Ordering::Relaxed) {
        if started.elapsed() >= max_duration {
            break;
        }
        if lost.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));

        if last_level.elapsed() >= LEVEL_INTERVAL {
            last_level = Instant::now();
            let guard = buffer
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let window = guard.get(level_cursor..).unwrap_or(&[]);
            let rms = root_mean_square(window);
            level_cursor = guard.len();
            drop(guard);

            // A gentle curve: raw RMS of speech sits low and would render a
            // flat line that misrepresents an active microphone.
            let level = (rms * 4.0).clamp(0.0, 1.0);
            level_out.store(level.to_bits(), Ordering::Relaxed);

            on_level(LevelSample {
                elapsed_ms: started.elapsed().as_millis() as u64,
                level,
            });
        }
    }

    let duration_ms = started.elapsed().as_millis() as u64;
    level_out.store(0.0_f32.to_bits(), Ordering::Relaxed);
    drop(stream);

    if lost.load(Ordering::Relaxed) {
        return Err(AppError::new(ErrorCode::MicrophoneLost));
    }

    let interleaved = {
        let guard = buffer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.clone()
    };
    let observed_peak = *peak.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let samples = resample_to_target(&interleaved, source_rate);

    Ok(CapturedAudio {
        samples,
        duration_ms,
        peak: observed_peak,
    })
}

fn build_stream(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    channels: usize,
    buffer: Arc<Mutex<Vec<f32>>>,
    peak: Arc<Mutex<f32>>,
    lost: Arc<AtomicBool>,
) -> AppResult<cpal::Stream> {
    let stream_config: cpal::StreamConfig = config.config();
    let error_lost = Arc::clone(&lost);
    let on_error = move |error: cpal::StreamError| {
        tracing::warn!(target: "audio", error = %error, "input stream error");
        error_lost.store(true, Ordering::Relaxed);
    };

    // Downmix to mono inside the callback: keeping stereo would double memory
    // for audio the model discards anyway.
    macro_rules! input_stream {
        ($sample:ty, $to_f32:expr) => {{
            let buffer = Arc::clone(&buffer);
            let peak = Arc::clone(&peak);
            device.build_input_stream(
                &stream_config,
                move |data: &[$sample], _: &cpal::InputCallbackInfo| {
                    let convert = $to_f32;
                    let mut guard = buffer
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    let mut local_peak = 0.0_f32;
                    for frame in data.chunks(channels) {
                        let mut sum = 0.0_f32;
                        for sample in frame {
                            sum += convert(*sample);
                        }
                        let mono = sum / channels as f32;
                        local_peak = local_peak.max(mono.abs());
                        guard.push(mono);
                    }
                    drop(guard);
                    let mut peak_guard =
                        peak.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    if local_peak > *peak_guard {
                        *peak_guard = local_peak;
                    }
                },
                on_error,
                None,
            )
        }};
    }

    let stream = match config.sample_format() {
        SampleFormat::F32 => input_stream!(f32, |value: f32| value),
        SampleFormat::I16 => {
            input_stream!(i16, |value: i16| value as f32 / i16::MAX as f32)
        }
        SampleFormat::U16 => {
            input_stream!(u16, |value: u16| (value as f32 / u16::MAX as f32) * 2.0
                - 1.0)
        }
        other => {
            tracing::warn!(target: "audio", format = ?other, "unsupported input sample format");
            return Err(AppError::new(ErrorCode::MicrophoneUnavailable));
        }
    };

    stream.map_err(|error| {
        tracing::warn!(target: "audio", error = %error, "could not build input stream");
        AppError::new(ErrorCode::MicrophonePermissionDenied)
    })
}

fn root_mean_square(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|sample| sample * sample).sum();
    (sum / samples.len() as f32).sqrt()
}

/// Linear resample to 16 kHz. Speech at this bandwidth does not justify a
/// windowed-sinc filter, and a heavier dependency would not improve what the
/// model hears.
fn resample_to_target(samples: &[f32], source_rate: u32) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    if source_rate == TARGET_SAMPLE_RATE {
        return samples.to_vec();
    }

    let ratio = TARGET_SAMPLE_RATE as f64 / source_rate as f64;
    let output_len = ((samples.len() as f64) * ratio).round() as usize;
    let mut output = Vec::with_capacity(output_len);

    for index in 0..output_len {
        let position = index as f64 / ratio;
        let left = position.floor() as usize;
        let right = (left + 1).min(samples.len() - 1);
        let weight = (position - left as f64) as f32;
        let a = samples.get(left).copied().unwrap_or(0.0);
        let b = samples.get(right).copied().unwrap_or(a);
        output.push(a + (b - a) * weight);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_preserves_duration_within_one_sample() {
        let one_second_at_48k = vec![0.0_f32; 48_000];
        let resampled = resample_to_target(&one_second_at_48k, 48_000);
        assert!((resampled.len() as i64 - TARGET_SAMPLE_RATE as i64).abs() <= 1);
    }

    #[test]
    fn resampling_is_a_noop_at_target_rate() {
        let samples = vec![0.1_f32, -0.2, 0.3];
        assert_eq!(resample_to_target(&samples, TARGET_SAMPLE_RATE), samples);
    }

    #[test]
    fn silence_is_detected_below_the_threshold() {
        let quiet = CapturedAudio {
            samples: vec![0.0; 16_000],
            duration_ms: 1_000,
            peak: 0.001,
        };
        assert!(quiet.is_silent());

        let spoken = CapturedAudio {
            samples: vec![0.0; 16_000],
            duration_ms: 1_000,
            peak: 0.2,
        };
        assert!(!spoken.is_silent());
    }

    #[test]
    fn rms_of_silence_is_zero() {
        assert_eq!(root_mean_square(&[0.0, 0.0, 0.0]), 0.0);
        assert_eq!(root_mean_square(&[]), 0.0);
    }
}
