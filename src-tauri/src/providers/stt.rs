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

/// Any transcript longer than this means something other than speech came back.
const MAX_TRANSCRIPT_CHARS: usize = 200_000;

/// Diagnostic output is truncated before it reaches the trace. It never reaches
/// the UI at all.
const MAX_DIAGNOSTIC_BYTES: usize = 8 * 1024;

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

        std::fs::create_dir_all(&self.work_dir)?;
        let output_prefix = self.work_dir.join(format!("stt-{}", uuid::Uuid::new_v4()));
        let transcript_path = output_prefix.with_extension("txt");

        // Fixed argument vector. No shell, no interpolation of user content:
        // every value here comes from the manifest or from paths this process
        // created itself.
        let mut command = Command::new(&executable);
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

        let waited = tokio::time::timeout(TRANSCRIBE_TIMEOUT, async {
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
