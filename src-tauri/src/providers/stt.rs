//! Local speech to text through the pinned `whisper-cli` sidecar.
//!
//! The subprocess is untrusted input in both directions: its arguments are
//! fixed and never assembled from user text, it runs without a shell, its
//! output is size-capped and validated as UTF-8, and a timeout kills it rather
//! than letting a stuck model hold the coordinator forever.

use super::{SttProvider, Transcription};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::model_store::ModelStore;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

/// Generous enough for a five-minute capture on the reference CPU, short enough
/// that a wedged process is not mistaken for slow work.
const TRANSCRIBE_TIMEOUT: Duration = Duration::from_secs(600);

/// Every caller hands over 16 kHz mono 16-bit PCM.
const WAV_BYTES_PER_SECOND: u64 = 32_000;

/// A dropped file can run to thirty minutes, and the flat floor above would
/// kill that legitimate job on a slower machine or with the larger model. The
/// ceiling grows with the audio — never shorter than real time, which the
/// small model beats sevenfold here — and never drops below the floor.
fn transcribe_timeout(wav_bytes: u64) -> Duration {
    TRANSCRIBE_TIMEOUT.max(Duration::from_secs(wav_bytes / WAV_BYTES_PER_SECOND))
}

/// Any transcript longer than this means something other than speech came back.
const MAX_TRANSCRIPT_CHARS: usize = 200_000;

/// Diagnostic output is truncated before it reaches the trace. It never reaches
/// the UI at all.
const MAX_DIAGNOSTIC_BYTES: usize = 8 * 1024;

/// Threads the sidecar is told to use.
///
/// whisper.cpp defaults to `min(4, cores)` and never looks again, which leaves
/// most of an eight-core machine idle. Measured here on a 60-second capture —
/// the exact length the transcription budget is scoped to — the small q5_1
/// model takes 11.2 s at four threads and 8.5 s at eight.
///
/// It does not keep paying: sixteen threads shaved a further 5% over eight,
/// and buying that would cost the other half of AC-AAT-experience-06, which
/// asks for a window that still scrolls and a Cancel that still answers while
/// the sidecar runs. Saturating every logical CPU is how that stops being true.
///
/// Half the logical count approximates the physical cores on SMT hardware, the
/// floor keeps small machines at the upstream default rather than below it, and
/// the final clamp keeps a one- or two-thread box from being oversubscribed.
fn clamp_threads(logical: usize) -> usize {
    (logical / 2).clamp(4, 8).min(logical.max(1))
}

fn worker_threads() -> usize {
    clamp_threads(
        std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(4),
    )
}

pub struct WhisperCliProvider {
    store: Arc<ModelStore>,
    /// Managed directory for the sidecar's `-of` output file.
    work_dir: PathBuf,
}

impl WhisperCliProvider {
    pub fn new(store: Arc<ModelStore>, work_dir: PathBuf) -> Self {
        Self { store, work_dir }
    }
}

impl SttProvider for WhisperCliProvider {
    fn is_ready(&self) -> bool {
        self.store.is_ready()
    }

    async fn transcribe(&self, wav_path: &Path) -> AppResult<Transcription> {
        let executable = self.store.executable_path();
        if !executable.is_file() {
            return Err(AppError::with_message(
                ErrorCode::ModelMissing,
                "O transcritor local ainda não está instalado.",
            ));
        }

        let model = self
            .store
            .active_model()
            .ok_or_else(|| AppError::new(ErrorCode::ModelMissing))?;
        let model_path = self.store.model_path(model);
        if !model_path.is_file() {
            return Err(AppError::new(ErrorCode::ModelMissing));
        }
        if !wav_path.is_file() {
            return Err(AppError::with_message(
                ErrorCode::TranscriptionFailed,
                "O áudio temporário não está mais disponível.",
            ));
        }

        let timeout = transcribe_timeout(
            std::fs::metadata(wav_path)
                .map(|meta| meta.len())
                .unwrap_or(0),
        );

        std::fs::create_dir_all(&self.work_dir)?;
        let output_prefix = self.work_dir.join(format!("stt-{}", uuid::Uuid::new_v4()));
        let transcript_path = output_prefix.with_extension("txt");

        // Fixed argument vector. No shell, no interpolation of user content:
        // every value here comes from the manifest or from paths this process
        // created itself.
        let mut command = Command::new(&executable);
        // A GUI parent does not prevent a console sidecar from creating its
        // own window. Keep diagnostics on the existing stderr pipe instead.
        #[cfg(target_os = "windows")]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        command
            .arg("--model")
            .arg(&model_path)
            .arg("--file")
            .arg(wav_path)
            .arg("--language")
            .arg(self.store.language())
            .arg("--output-txt")
            .arg("--output-file")
            .arg(&output_prefix)
            .arg("--no-timestamps")
            .arg("--no-prints")
            .arg("--threads")
            .arg(worker_threads().to_string())
            .current_dir(&self.work_dir)
            .stdin(Stdio::null())
            // The transcript is written to a file by `--output-file`. Piping
            // stdout without ever reading it would let a full pipe block the
            // child forever, turning every transcription into a timeout.
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = command.spawn().map_err(|error| {
            tracing::error!(target: "stt", kind = ?error.kind(), "sidecar failed to start");
            AppError::with_message(
                ErrorCode::TranscriptionFailed,
                "O transcritor local não pôde ser iniciado.",
            )
        })?;

        let mut stderr_pipe = child.stderr.take();

        // stderr is drained concurrently with the wait, and drained *fully*:
        // only the first `MAX_DIAGNOSTIC_BYTES` are retained, but the rest is
        // still read and discarded so a chatty sidecar can never deadlock on a
        // pipe this process stopped consuming.
        let drain = async {
            let mut kept: Vec<u8> = Vec::new();
            let Some(stderr) = stderr_pipe.as_mut() else {
                return kept;
            };
            let mut chunk = [0_u8; 4096];
            loop {
                match stderr.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(read) => {
                        if kept.len() < MAX_DIAGNOSTIC_BYTES {
                            let room = MAX_DIAGNOSTIC_BYTES - kept.len();
                            kept.extend_from_slice(&chunk[..read.min(room)]);
                        }
                    }
                }
            }
            kept
        };

        let waited = tokio::time::timeout(timeout, async {
            let (status, diagnostic) = tokio::join!(child.wait(), drain);
            (status, diagnostic)
        })
        .await;

        let (status, stderr_buffer) = match waited {
            Ok((Ok(status), diagnostic)) => (status, diagnostic),
            Ok((Err(error), _)) => {
                tracing::error!(target: "stt", kind = ?error.kind(), "sidecar wait failed");
                cleanup(&transcript_path);
                return Err(AppError::new(ErrorCode::TranscriptionFailed));
            }
            Err(_) => {
                // kill() reaps this child; whisper-cli spawns no descendants of
                // its own, so there is no orphan tree to sweep.
                let _ = child.kill().await;
                cleanup(&transcript_path);
                return Err(AppError::new(ErrorCode::TranscriptionTimeout));
            }
        };

        if !status.success() {
            let diagnostic = String::from_utf8_lossy(&stderr_buffer);
            tracing::warn!(
                target: "stt",
                code = status.code().unwrap_or(-1),
                diagnostic_len = diagnostic.len(),
                "sidecar exited with failure"
            );
            cleanup(&transcript_path);
            // A model file that exists but cannot be loaded is corruption, not
            // a transcription problem, and Repair is the right recovery.
            let corrupted =
                diagnostic.contains("failed to load") || diagnostic.contains("invalid model");
            return Err(AppError::new(if corrupted {
                ErrorCode::ModelCorrupted
            } else {
                ErrorCode::TranscriptionFailed
            }));
        }

        let raw = std::fs::read(&transcript_path).map_err(|error| {
            tracing::error!(target: "stt", kind = ?error.kind(), "transcript file unreadable");
            AppError::new(ErrorCode::TranscriptionFailed)
        })?;
        cleanup(&transcript_path);

        let text = String::from_utf8(raw)
            .map_err(|_| {
                tracing::error!(target: "stt", "transcript was not valid utf-8");
                AppError::new(ErrorCode::TranscriptionFailed)
            })?
            .trim()
            .to_string();

        if text.chars().count() > MAX_TRANSCRIPT_CHARS {
            return Err(AppError::with_message(
                ErrorCode::TranscriptionFailed,
                "A transcrição retornou um volume de texto acima do esperado.",
            ));
        }
        if text.is_empty() {
            return Err(AppError::new(ErrorCode::SilentCapture));
        }

        Ok(Transcription {
            text,
            language: self.store.language().to_string(),
        })
    }
}

fn cleanup(path: &Path) {
    if path.exists() {
        if let Err(error) = std::fs::remove_file(path) {
            tracing::warn!(target: "stt", kind = ?error.kind(), "temporary transcript not removed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clamp_threads, transcribe_timeout, TRANSCRIBE_TIMEOUT};
    use std::time::Duration;

    #[test]
    fn a_capture_keeps_the_flat_floor() {
        // Five minutes of 16 kHz mono 16-bit.
        assert_eq!(transcribe_timeout(5 * 60 * 32_000), TRANSCRIBE_TIMEOUT);
        assert_eq!(transcribe_timeout(0), TRANSCRIBE_TIMEOUT);
    }

    #[test]
    fn a_thirty_minute_file_gets_at_least_real_time() {
        assert_eq!(
            transcribe_timeout(30 * 60 * 32_000),
            Duration::from_secs(30 * 60)
        );
    }

    #[test]
    fn thread_count_uses_half_the_logical_cpus_and_stops_at_eight() {
        // The reference machine: eight physical cores behind sixteen threads.
        assert_eq!(clamp_threads(16), 8);
        assert_eq!(clamp_threads(12), 6);
        assert_eq!(clamp_threads(8), 4);
    }

    #[test]
    fn thread_count_never_drops_below_the_upstream_default_on_small_machines() {
        // whisper.cpp itself would use min(4, cores) here. Half of four is two,
        // and shipping a change that makes a small machine slower than the
        // stock sidecar would be a regression wearing an optimisation's name.
        assert_eq!(clamp_threads(4), 4);
        assert_eq!(clamp_threads(6), 4);
    }

    #[test]
    fn thread_count_never_oversubscribes_a_tiny_machine() {
        assert_eq!(clamp_threads(2), 2);
        assert_eq!(clamp_threads(1), 1);
        // available_parallelism() cannot return zero, but the clamp must not
        // hand the sidecar a zero if that assumption ever changes.
        assert_eq!(clamp_threads(0), 1);
    }

    #[test]
    fn thread_count_stays_within_eight_however_wide_the_machine_is() {
        assert_eq!(clamp_threads(64), 8);
        assert_eq!(clamp_threads(256), 8);
    }
}
