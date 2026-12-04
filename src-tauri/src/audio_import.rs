//! Decoding an audio or video file dropped on the window.
//!
//! The file is the user's own, but its bytes are still untrusted input: the
//! container and codec parsing run in safe Rust (symphonia forbids `unsafe`),
//! the decoded audio is bounded by duration while it grows rather than after,
//! and nothing about the file — not even its name — reaches the log.
//!
//! The output is the same `CapturedAudio` the microphone produces, so from here
//! on an imported file and a recording take exactly one path: silence check,
//! temporary WAV, sidecar, result, Keep.

use crate::audio_capture::{CapturedAudio, TARGET_SAMPLE_RATE};
use crate::error::{AppError, AppResult, ErrorCode};
use std::path::Path;
use std::time::Duration;
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as MediaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Ceiling for a dropped file, chosen by the owner on 2026-11-13. At 16 kHz
/// mono 16-bit it stays under `KEPT_AUDIO_MAX_BYTES`, so Keep still plays back,
/// and on the reference CPU it transcribes in roughly four to five minutes.
pub const MAX_IMPORT_DURATION: Duration = Duration::from_secs(30 * 60);

/// Decodes `path` into 16 kHz mono, refusing anything longer than
/// `max_duration`.
pub fn decode_file(path: &Path, max_duration: Duration) -> AppResult<CapturedAudio> {
    let file = std::fs::File::open(path).map_err(|error| {
        tracing::warn!(target: "import", kind = ?error.kind(), "dropped file could not be opened");
        AppError::with_message(
            ErrorCode::StorageReadFailed,
            "Não foi possível abrir o arquivo arrastado.",
        )
    })?;

    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
        hint.with_extension(&extension.to_ascii_lowercase());
    }

    let source = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            source,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_| unsupported())?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| {
            AppError::with_message(
                ErrorCode::InvalidInput,
                "Este arquivo não tem uma faixa de áudio.",
            )
        })?
        .clone();
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(unsupported)?;

    if params.codec == CODEC_ID_OPUS {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Áudio Opus (como os do WhatsApp e do Telegram) ainda não é suportado. Converta para MP3 ou WAV e tente de novo.",
        ));
    }

    let max_samples = max_duration.as_secs() * u64::from(TARGET_SAMPLE_RATE);

    // Refuse up front when the container already says the answer, instead of
    // spending seconds decoding half an hour of audio only to throw it away.
    let declared_samples = match (track.num_frames, params.sample_rate) {
        (Some(frames), Some(rate)) if rate > 0 => {
            Some(frames.saturating_mul(u64::from(TARGET_SAMPLE_RATE)) / u64::from(rate))
        }
        _ => None,
    };
    if declared_samples.is_some_and(|samples| samples > max_samples) {
        return Err(too_long(max_duration));
    }

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|_| unsupported())?;

    // Reserved from the declared length so a long file does not pay for the
    // doubling growth of a Vec; capped so a lying header cannot ask for more
    // than the limit allows.
    let reserve = declared_samples.unwrap_or(0).min(max_samples) as usize;
    let mut samples: Vec<f32> = Vec::with_capacity(reserve);
    let mut interleaved: Vec<f32> = Vec::new();
    let mut mono: Vec<f32> = Vec::new();
    let mut resampler: Option<LinearResampler> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A chained OGG stream or a file cut short both end what can be
            // read; whatever decoded before that point is still the user's.
            Err(MediaError::ResetRequired) => break,
            Err(MediaError::IoError(error))
                if error.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(_) if !samples.is_empty() => {
                tracing::warn!(target: "import", "container error after partial decode; keeping what was read");
                break;
            }
            Err(_) => return Err(unsupported()),
        };

        if packet.track_id != track.id {
            continue;
        }

        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            // One corrupt packet costs a few milliseconds of audio, not the file.
            Err(MediaError::DecodeError(_)) | Err(MediaError::IoError(_)) => continue,
            Err(_) => return Err(unsupported()),
        };

        let channels = buffer.num_planes().max(1);
        let rate = buffer.spec().rate();
        if rate == 0 {
            return Err(unsupported());
        }
        buffer.copy_to_vec_interleaved(&mut interleaved);
        downmix(&interleaved, channels, &mut mono);

        let resampler = resampler.get_or_insert_with(|| LinearResampler::new(rate));
        if resampler.source_rate != rate {
            // Rare enough (some broadcast captures) that refusing honestly beats
            // a resampler that silently drifts.
            return Err(AppError::with_message(
                ErrorCode::InvalidInput,
                "Este arquivo muda de taxa de amostragem no meio e não pode ser transcrito.",
            ));
        }
        resampler.push(&mono, &mut samples);

        if samples.len() as u64 > max_samples {
            return Err(too_long(max_duration));
        }
    }

    if samples.is_empty() {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Nenhum áudio pôde ser lido deste arquivo.",
        ));
    }

    let peak = samples
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    let duration_ms = samples.len() as u64 * 1000 / u64::from(TARGET_SAMPLE_RATE);
    Ok(CapturedAudio {
        samples,
        duration_ms,
        peak,
    })
}

fn unsupported() -> AppError {
    AppError::with_message(
        ErrorCode::InvalidInput,
        "Formato não suportado. Use WAV, MP3, M4A, MP4, AAC, FLAC ou OGG.",
    )
}

fn too_long(max_duration: Duration) -> AppError {
    AppError::with_message(
        ErrorCode::InvalidInput,
        format!(
            "O arquivo passa de {} minutos, o limite para transcrever um arquivo.",
            max_duration.as_secs() / 60
        ),
    )
}

/// Averages interleaved channels into one, reusing `out`'s allocation.
fn downmix(interleaved: &[f32], channels: usize, out: &mut Vec<f32>) {
    out.clear();
    if channels == 1 {
        out.extend_from_slice(interleaved);
        return;
    }
    let scale = 1.0 / channels as f32;
    out.extend(
        interleaved
            .chunks_exact(channels)
            .map(|frame| frame.iter().sum::<f32>() * scale),
    );
}

/// Linear resampling to 16 kHz, fed one packet at a time.
///
/// Same filter as the microphone path (`audio_capture::resample_to_target`),
/// but streaming: the position carries across packets and the last sample of
/// each packet is kept for the next interpolation. Resampling every packet on
/// its own would round each packet's length and click at every boundary — over
/// half an hour of MP3 frames that rounding alone drifts by seconds.
struct LinearResampler {
    source_rate: u32,
    /// Source samples per output sample.
    step: f64,
    /// Absolute source position of the next output sample.
    next: f64,
    /// Source samples consumed before the current chunk.
    consumed: u64,
    /// Final sample of the previous chunk.
    last: f32,
}

impl LinearResampler {
    fn new(source_rate: u32) -> Self {
        Self {
            source_rate,
            step: f64::from(source_rate) / f64::from(TARGET_SAMPLE_RATE),
            next: 0.0,
            consumed: 0,
            last: 0.0,
        }
    }

    fn push(&mut self, chunk: &[f32], out: &mut Vec<f32>) {
        let Some(&final_sample) = chunk.last() else {
            return;
        };
        if self.source_rate == TARGET_SAMPLE_RATE {
            out.extend_from_slice(chunk);
            return;
        }

        let start = self.consumed;
        let end = start + chunk.len() as u64;
        let previous = self.last;
        let at = |index: u64| -> f32 {
            if index < start {
                previous
            } else {
                chunk[(index - start) as usize]
            }
        };

        // Both neighbours of an output sample must already be known, so the
        // loop stops one source sample short of the chunk's end and the next
        // chunk picks the position up from there.
        while self.next < (end - 1) as f64 {
            let left = self.next.floor() as u64;
            let weight = (self.next - left as f64) as f32;
            let a = at(left);
            let b = at(left + 1);
            out.push(a + (b - a) * weight);
            self.next += self.step;
        }

        self.last = final_sample;
        self.consumed = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn write_wav(path: &Path, rate: u32, channels: u16, frames: &[Vec<f32>]) {
        let spec = hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for frame in frames {
            for sample in frame {
                writer
                    .write_sample((sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
                    .unwrap();
            }
        }
        writer.finalize().unwrap();
    }

    fn tone(rate: u32, seconds: f32, amplitude: f32) -> Vec<f32> {
        let count = (rate as f32 * seconds) as usize;
        (0..count)
            .map(|index| amplitude * (TAU * 440.0 * index as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn stereo_44k_wav_becomes_16k_mono_of_the_same_length() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("entrevista.wav");
        let left = tone(44_100, 2.0, 0.5);
        let frames: Vec<Vec<f32>> = left.iter().map(|&sample| vec![sample, sample]).collect();
        write_wav(&path, 44_100, 2, &frames);

        let audio = decode_file(&path, MAX_IMPORT_DURATION).unwrap();

        assert!(
            (audio.duration_ms as i64 - 2000).abs() <= 2,
            "{}",
            audio.duration_ms
        );
        assert!((audio.samples.len() as i64 - 32_000).abs() <= 2);
        assert!(!audio.is_silent());
        assert!((audio.peak - 0.5).abs() < 0.02, "peak {}", audio.peak);
    }

    #[test]
    fn opposite_channels_cancel_in_the_downmix() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fase.wav");
        let signal = tone(16_000, 1.0, 0.5);
        let frames: Vec<Vec<f32>> = signal.iter().map(|&sample| vec![sample, -sample]).collect();
        write_wav(&path, 16_000, 2, &frames);

        let audio = decode_file(&path, MAX_IMPORT_DURATION).unwrap();

        // The flow's silence check must see what the model would hear.
        assert!(audio.is_silent(), "peak {}", audio.peak);
    }

    #[test]
    fn a_file_over_the_limit_is_refused_with_the_limit_in_the_message() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("longo.wav");
        let frames: Vec<Vec<f32>> = tone(8_000, 3.0, 0.3).into_iter().map(|s| vec![s]).collect();
        write_wav(&path, 8_000, 1, &frames);

        // A limit expressed in whole minutes cannot be exercised with a
        // three-second fixture, so the test drives the same check with seconds.
        let error = decode_file(&path, Duration::from_secs(2)).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("limite"), "{}", error.message);
    }

    #[test]
    fn a_file_that_is_not_media_is_refused_as_unsupported() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notas.mp3");
        std::fs::write(
            &path,
            "isto não é áudio, só texto com extensão de mp3".repeat(40),
        )
        .unwrap();

        let error = decode_file(&path, MAX_IMPORT_DURATION).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn a_missing_file_reports_that_it_could_not_be_opened() {
        let dir = tempfile::tempdir().unwrap();
        let error = decode_file(&dir.path().join("sumiu.wav"), MAX_IMPORT_DURATION).unwrap_err();

        assert_eq!(error.code, ErrorCode::StorageReadFailed);
    }

    /// Ogg pages carry a CRC-32 (polynomial 0x04c11db7, no reflection) that the
    /// reader verifies, so the fixture has to compute it.
    fn ogg_crc(data: &[u8]) -> u32 {
        let mut crc = 0_u32;
        for &byte in data {
            crc ^= u32::from(byte) << 24;
            for _ in 0..8 {
                crc = if crc & 0x8000_0000 != 0 {
                    (crc << 1) ^ 0x04c1_1db7
                } else {
                    crc << 1
                };
            }
        }
        crc
    }

    fn ogg_page(header_type: u8, granule: u64, sequence: u32, packet: &[u8]) -> Vec<u8> {
        assert!(packet.len() < 255);
        let mut page = Vec::new();
        page.extend_from_slice(b"OggS");
        page.push(0);
        page.push(header_type);
        page.extend_from_slice(&granule.to_le_bytes());
        page.extend_from_slice(&0x5eed_u32.to_le_bytes());
        page.extend_from_slice(&sequence.to_le_bytes());
        page.extend_from_slice(&0_u32.to_le_bytes());
        page.push(1);
        page.push(packet.len() as u8);
        page.extend_from_slice(packet);
        let crc = ogg_crc(&page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());
        page
    }

    #[test]
    fn whatsapp_style_ogg_opus_is_named_instead_of_called_corrupt() {
        // RFC 7845 identification and comment headers: mono, 48 kHz, no gain.
        let mut head = b"OpusHead".to_vec();
        head.extend_from_slice(&[1, 1]);
        head.extend_from_slice(&312_u16.to_le_bytes());
        head.extend_from_slice(&48_000_u32.to_le_bytes());
        head.extend_from_slice(&0_i16.to_le_bytes());
        head.push(0);
        let mut tags = b"OpusTags".to_vec();
        tags.extend_from_slice(&4_u32.to_le_bytes());
        tags.extend_from_slice(b"test");
        tags.extend_from_slice(&0_u32.to_le_bytes());

        let mut bytes = ogg_page(0x02, 0, 0, &head);
        bytes.extend(ogg_page(0x00, 0, 1, &tags));
        // One 20 ms silent frame (TOC 0xF8 = CELT FB 20 ms) closes the stream.
        bytes.extend(ogg_page(0x04, 960, 2, &[0xf8, 0xff, 0xfe]));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("PTT-20261113-WA0001.ogg");
        std::fs::write(&path, bytes).unwrap();

        let error = decode_file(&path, MAX_IMPORT_DURATION).unwrap_err();

        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("Opus"), "{}", error.message);
    }

    #[test]
    fn streaming_resampler_is_exact_on_a_ramp_across_packet_boundaries() {
        // Linear interpolation of a linear signal is exact, so any error at a
        // packet boundary shows up as a value off the ramp.
        let rate = 44_100;
        let ramp: Vec<f32> = (0..rate).map(|index| index as f32 / rate as f32).collect();
        let mut resampler = LinearResampler::new(rate);
        let mut out = Vec::new();
        for chunk in ramp.chunks(1152) {
            resampler.push(chunk, &mut out);
        }

        let step = rate as f64 / TARGET_SAMPLE_RATE as f64;
        for (index, value) in out.iter().enumerate() {
            let expected = (index as f64 * step / rate as f64) as f32;
            assert!(
                (value - expected).abs() < 1e-4,
                "sample {index}: {value} vs {expected}"
            );
        }
        assert!((out.len() as i64 - TARGET_SAMPLE_RATE as i64).abs() <= 1);
    }

    #[test]
    fn streaming_resampler_matches_the_length_of_one_second_at_48k_in_odd_chunks() {
        let mut resampler = LinearResampler::new(48_000);
        let mut out = Vec::new();
        let input = vec![0.25_f32; 48_000];
        for chunk in input.chunks(1023) {
            resampler.push(chunk, &mut out);
        }
        assert!((out.len() as i64 - 16_000).abs() <= 1, "{}", out.len());
    }

    #[test]
    fn downmix_averages_each_frame() {
        let mut out = Vec::new();
        downmix(&[1.0, 0.0, 0.5, 0.5, -1.0, 1.0], 2, &mut out);
        assert_eq!(out, vec![0.5, 0.5, 0.0]);
    }
}
