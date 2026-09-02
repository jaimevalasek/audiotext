//! Provider boundaries.
//!
//! Each external capability sits behind a narrow trait so the app can degrade
//! one boundary without taking the others down. V1 allows exactly one provider
//! per category: no routing, no silent fallback, no two implementations
//! competing at runtime.
//!
//! `tts` carries the speech boundary. Its engine is a gate, not a default: see
//! the module docs for what is implemented ahead of that decision and why.

pub mod llm;
pub mod secrets;
pub mod stt;
pub mod tts;

use crate::error::AppResult;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Transcription {
    /// Exactly what the model produced, before any normalisation the UI adds.
    pub text: String,
    pub language: String,
}

/// Speech to text over a materialised WAV file.
#[allow(async_fn_in_trait)]
pub trait SttProvider {
    /// True when the sidecar and its model are both installed and verified.
    fn is_ready(&self) -> bool;

    /// Transcribes a 16 kHz mono WAV. Implementations must enforce their own
    /// timeout and must not leave a child process behind on cancellation.
    async fn transcribe(&self, wav_path: &Path) -> AppResult<Transcription>;
}
