//! The local event log (AC-AAT-data-02).
//!
//! The requirement is a negative one — audio, text, clipboard content,
//! explanations and credentials must never appear — and a negative requirement
//! enforced by review is a requirement that lasts until the next hurried commit.
//!
//! So it is enforced by the type: an event is a closed enum plus numbers. There
//! is no field of this module that can hold a sentence the user wrote. The
//! rendering test asserts the shape of the whole line, which is what makes
//! "nothing else can get in" a fact rather than a habit.

use crate::error::ErrorCode;
use chrono::Utc;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Rotates at this size, keeping one previous generation. A log that can grow
/// without bound is a second storage problem hiding inside a diagnostic.
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// The events worth recording. Adding one is a deliberate act; there is no
/// generic "log this string" door.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    CaptureStarted,
    CaptureCompleted,
    TranscriptionCompleted,
    ExplainRequested,
    ExplainCompleted,
    SuggestionRequested,
    IdeaPersisted,
    IdeaDeleted,
    AudioRemoved,
    AudioPlayed,
    ExportCompleted,
    RestoreCompleted,
    ModelInstall,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CaptureStarted => "capture_started",
            Self::CaptureCompleted => "capture_completed",
            Self::TranscriptionCompleted => "transcription_completed",
            Self::ExplainRequested => "explain_requested",
            Self::ExplainCompleted => "explain_completed",
            Self::SuggestionRequested => "suggestion_requested",
            Self::IdeaPersisted => "idea_persisted",
            Self::IdeaDeleted => "idea_deleted",
            Self::AudioRemoved => "audio_removed",
            Self::AudioPlayed => "audio_played",
            Self::ExportCompleted => "export_completed",
            Self::RestoreCompleted => "restore_completed",
            Self::ModelInstall => "model_install",
        }
    }

    /// Every variant, so the rendering test can prove the whole surface rather
    /// than the three someone remembered.
    pub const ALL: [EventKind; 13] = [
        Self::CaptureStarted,
        Self::CaptureCompleted,
        Self::TranscriptionCompleted,
        Self::ExplainRequested,
        Self::ExplainCompleted,
        Self::SuggestionRequested,
        Self::IdeaPersisted,
        Self::IdeaDeleted,
        Self::AudioRemoved,
        Self::AudioPlayed,
        Self::ExportCompleted,
        Self::RestoreCompleted,
        Self::ModelInstall,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    /// The boundary refused before doing anything.
    Refused,
    Failed,
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Refused => "refused",
            Self::Failed => "failed",
        }
    }
}

/// One recorded fact. Durations, sizes and counts only.
#[derive(Debug, Clone, Copy)]
pub struct Event {
    pub kind: EventKind,
    pub outcome: Outcome,
    /// The machine code the user saw, when there was one. It is a closed enum,
    /// so it can name a failure without describing it.
    pub code: Option<ErrorCode>,
    pub duration_ms: Option<u64>,
    pub bytes: Option<u64>,
    pub items: Option<u64>,
}

impl Event {
    pub fn ok(kind: EventKind) -> Self {
        Self {
            kind,
            outcome: Outcome::Ok,
            code: None,
            duration_ms: None,
            bytes: None,
            items: None,
        }
    }

    pub fn failed(kind: EventKind, code: ErrorCode) -> Self {
        Self {
            outcome: Outcome::Failed,
            code: Some(code),
            ..Self::ok(kind)
        }
    }

    pub fn refused(kind: EventKind, code: ErrorCode) -> Self {
        Self {
            outcome: Outcome::Refused,
            code: Some(code),
            ..Self::ok(kind)
        }
    }

    pub fn with_duration(mut self, duration_ms: u64) -> Self {
        self.duration_ms = Some(duration_ms);
        self
    }

    pub fn with_bytes(mut self, bytes: u64) -> Self {
        self.bytes = Some(bytes);
        self
    }

    pub fn with_items(mut self, items: u64) -> Self {
        self.items = Some(items);
        self
    }
}

/// The error code as a stable token.
///
/// `Debug` would print the Rust variant name; going through serde gives the
/// same `snake_case` the window receives, so a line in the log and a message on
/// screen name the same thing.
fn code_token(code: ErrorCode) -> String {
    serde_json::to_string(&code)
        .unwrap_or_default()
        .trim_matches('"')
        .to_string()
}

/// Renders one line. This function is the whole privacy boundary of the log.
pub fn render(event: &Event, timestamp: &str) -> String {
    let mut line = format!(
        "{timestamp} {} {}",
        event.kind.as_str(),
        event.outcome.as_str()
    );
    if let Some(code) = event.code {
        line.push_str(&format!(" code={}", code_token(code)));
    }
    if let Some(duration) = event.duration_ms {
        line.push_str(&format!(" duration_ms={duration}"));
    }
    if let Some(bytes) = event.bytes {
        line.push_str(&format!(" bytes={bytes}"));
    }
    if let Some(items) = event.items {
        line.push_str(&format!(" items={items}"));
    }
    line
}

/// Appends events to a bounded file.
///
/// Recording is best effort by design: a log that could fail a save would be a
/// diagnostic costing the user their work.
#[derive(Debug)]
pub struct EventLog {
    path: PathBuf,
    write_lock: Mutex<()>,
}

impl EventLog {
    pub fn new(logs_dir: &Path) -> Self {
        Self {
            path: logs_dir.join("audiotext.log"),
            write_lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn record(&self, event: Event) {
        let line = render(&event, &Utc::now().to_rfc3339());
        if let Err(error) = self.append(&line) {
            tracing::warn!(target: "observability", kind = ?error.kind(), "event could not be recorded");
        }
    }

    fn append(&self, line: &str) -> std::io::Result<()> {
        let _guard = self.write_lock.lock().unwrap_or_else(|error| {
            // A poisoned lock means a previous writer panicked. The log is not
            // worth propagating that into the caller's operation.
            error.into_inner()
        });

        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if std::fs::metadata(&self.path)
            .map(|meta| meta.len())
            .unwrap_or(0)
            >= MAX_LOG_BYTES
        {
            let _ = std::fs::rename(&self.path, self.path.with_extension("log.1"));
        }

        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(file, "{line}")
    }

    /// The last `limit` lines, newest first, for the privacy panel.
    ///
    /// The user being able to read the log inside the app is what turns "we do
    /// not record your text" from a claim into something they can check.
    pub fn tail(&self, limit: usize) -> Vec<String> {
        let Ok(contents) = std::fs::read_to_string(&self.path) else {
            return Vec::new();
        };
        contents
            .lines()
            .rev()
            .filter(|line| !line.trim().is_empty())
            .take(limit)
            .map(str::to_string)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The assertion that keeps the log a log.
    ///
    /// Every token is either the timestamp, a known kind, a known outcome, or
    /// `key=value` where the value is digits or a snake_case code. A field
    /// carrying a sentence would break this the moment it was added.
    #[test]
    fn every_event_renders_only_allowlisted_tokens() {
        let codes = [
            ErrorCode::MicrophonePermissionDenied,
            ErrorCode::LlmUnauthorized,
            ErrorCode::StorageWriteFailed,
            ErrorCode::Cancelled,
        ];

        for kind in EventKind::ALL {
            for outcome in [Outcome::Ok, Outcome::Refused, Outcome::Failed] {
                for code in codes {
                    let event = Event {
                        kind,
                        outcome,
                        code: Some(code),
                        duration_ms: Some(1234),
                        bytes: Some(9_876_543),
                        items: Some(12),
                    };
                    let line = render(&event, "2026-08-13T12:00:00+00:00");
                    let mut tokens = line.split(' ');

                    assert_eq!(tokens.next(), Some("2026-08-13T12:00:00+00:00"));
                    assert_eq!(tokens.next(), Some(kind.as_str()));
                    assert_eq!(tokens.next(), Some(outcome.as_str()));

                    for token in tokens {
                        let (key, value) = token.split_once('=').expect("token sem chave");
                        assert!(
                            ["code", "duration_ms", "bytes", "items"].contains(&key),
                            "chave inesperada: {key}"
                        );
                        let acceptable = value.chars().all(|character| {
                            character.is_ascii_digit()
                                || character == '_'
                                || character.is_ascii_lowercase()
                        });
                        assert!(acceptable, "valor inesperado: {value}");
                    }
                }
            }
        }
    }

    #[test]
    fn an_event_without_optional_fields_renders_three_tokens() {
        let line = render(&Event::ok(EventKind::CaptureStarted), "T");
        assert_eq!(line, "T capture_started ok");
    }

    /// `scripts/benchmark-windows.ps1` parses this exact line shape, and it
    /// needs both halves: `duration_ms` is the p95, and `bytes` is how the
    /// capture length is recovered so the budget can keep the scope the PRD
    /// gives it — 15 s for captures of up to 60 seconds, not 15 s for any
    /// recording. Drop the size here and that gate silently widens back into
    /// the flat ceiling that failed on three-minute captures it never covered.
    #[test]
    fn a_transcription_line_carries_both_the_duration_and_the_capture_size() {
        let line = render(
            &Event::ok(EventKind::TranscriptionCompleted)
                .with_duration(8_498)
                .with_bytes(1_920_044),
            "T",
        );
        assert_eq!(
            line,
            "T transcription_completed ok duration_ms=8498 bytes=1920044"
        );
    }

    /// This event carried only a size for a while, so the 3-second budget
    /// filtered on a `duration_ms` that was never written and reported "sem
    /// amostras" however much the app was used.
    #[test]
    fn a_played_audio_line_carries_a_duration_the_budget_can_read() {
        let line = render(
            &Event::ok(EventKind::AudioPlayed)
                .with_duration(12)
                .with_bytes(1_338_924),
            "T",
        );
        assert_eq!(line, "T audio_played ok duration_ms=12 bytes=1338924");
    }

    #[test]
    fn the_code_token_matches_what_the_window_receives() {
        assert_eq!(code_token(ErrorCode::LlmRateLimited), "llm_rate_limited");
    }

    #[test]
    fn events_are_appended_and_read_back_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let log = EventLog::new(dir.path());

        log.record(Event::ok(EventKind::CaptureStarted));
        log.record(Event::failed(
            EventKind::TranscriptionCompleted,
            ErrorCode::TranscriptionTimeout,
        ));

        let lines = log.tail(10);
        assert_eq!(lines.len(), 2);
        assert!(
            lines[0].contains("transcription_completed failed"),
            "{:?}",
            lines
        );
        assert!(lines[1].contains("capture_started ok"), "{:?}", lines);
    }

    /// The log must not become a storage problem of its own.
    #[test]
    fn the_log_rotates_instead_of_growing_without_bound() {
        let dir = tempfile::tempdir().unwrap();
        let log = EventLog::new(dir.path());
        std::fs::create_dir_all(dir.path()).unwrap();
        std::fs::write(log.path(), vec![b'x'; MAX_LOG_BYTES as usize + 1]).unwrap();

        log.record(Event::ok(EventKind::CaptureStarted));

        assert!(dir.path().join("audiotext.log.1").exists());
        assert!(std::fs::metadata(log.path()).unwrap().len() < MAX_LOG_BYTES);
    }

    /// A missing log is an empty list, never a failure the caller has to handle.
    #[test]
    fn reading_a_log_that_does_not_exist_yet_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(EventLog::new(dir.path()).tail(10).is_empty());
    }
}
