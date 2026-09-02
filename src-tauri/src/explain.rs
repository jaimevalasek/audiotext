//! The explain quick flow.
//!
//! Same shape as the capture side of `quick_flow`: a machine with no I/O, so
//! `tests/llm_boundary.rs` can drive every path — consent, cancellation after
//! transmission, regeneration, each failure — without a clipboard, a network or
//! a key.
//!
//! Two things are structural rather than incidental:
//!
//! * The full clipboard snapshot stays here, in Rust. The webview receives a
//!   bounded preview and the character count, which is what the user needs in
//!   order to decide, without shipping a 20.000-character blob into the DOM.
//! * Every completion carries the `generation` it was started under. A late
//!   answer from a request the user already cancelled is dropped instead of
//!   painting itself over an idle window.

use crate::error::{AppError, AppResult, ErrorCode};
use crate::settings::SOURCE_MAX_CHARS;
use serde::Serialize;

/// How much of the snapshot the preview shows before it says "and N more".
pub const PREVIEW_MAX_CHARS: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExplainStage {
    #[default]
    Idle,
    /// The snapshot and the destination are on screen, waiting for the user.
    Preview,
    Generating,
    Result,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainResult {
    pub explanation: String,
    /// Provenance shown on the card and persisted with the idea.
    pub generated_by: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainFailure {
    pub code: ErrorCode,
    pub message: String,
    /// True when the source text had already left the machine when this failed.
    /// The UI says so instead of implying nothing was sent.
    pub transmitted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainSnapshot {
    pub stage: ExplainStage,
    /// Bounded excerpt of the clipboard snapshot; empty while idle.
    pub source_preview: String,
    pub source_chars: usize,
    /// True when `source_preview` is shorter than the snapshot it came from.
    pub preview_truncated: bool,
    /// Host and model, in words, for every stage that can still send.
    pub destination: String,
    /// True when this destination has never been authorised.
    pub first_use: bool,
    /// Trusted mode, already reduced to "and the destination has not changed".
    pub trusted_mode: bool,
    /// True once bytes left the machine for the current attempt.
    pub transmitted: bool,
    pub result: Option<ExplainResult>,
    pub failure: Option<ExplainFailure>,
}

/// Where a gesture landed, so the caller knows whether to send immediately.
#[derive(Debug, PartialEq, Eq)]
pub enum ExplainOpening {
    /// Trusted mode: the request starts now, with the destination still visible.
    Sending,
    /// The preview is on screen and nothing has been sent.
    AwaitingConsent,
}

#[derive(Debug, Default)]
pub struct ExplainFlow {
    stage: ExplainStage,
    /// The whole snapshot. Never leaves Rust except inside a request body.
    source: Option<String>,
    destination: String,
    first_use: bool,
    trusted_mode: bool,
    transmitted: bool,
    result: Option<ExplainResult>,
    failure: Option<ExplainFailure>,
    /// Bumped by every cancel and every regenerate. An in-flight request whose
    /// generation no longer matches is discarded on arrival.
    generation: u64,
    /// Held between accepting the gesture and having a source, so a second
    /// gesture in that window cannot open a parallel flow.
    acquiring: bool,
}

impl ExplainFlow {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stage(&self) -> ExplainStage {
        self.stage
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// True whenever this flow owns the coordinator.
    pub fn is_active(&self) -> bool {
        self.acquiring || self.stage != ExplainStage::Idle
    }

    /// True while something is genuinely in flight, which is what Exit must
    /// confirm against.
    pub fn is_working(&self) -> bool {
        self.acquiring || self.stage == ExplainStage::Generating
    }

    /// Claims the flow before the clipboard is read. The read itself can take
    /// long enough for a second gesture to slip in otherwise — the same gap the
    /// capture side closes with `acquiring`.
    pub fn claim(&mut self) {
        self.acquiring = true;
    }

    /// Releases a claim that never became a flow.
    pub fn claim_failed(&mut self) {
        self.acquiring = false;
    }

    /// Validates a clipboard snapshot before anything else happens to it.
    ///
    /// This is the whole of AC-AAT-explain-01's "barred before the network":
    /// the rejection happens here, in a pure function, with no client built and
    /// no socket opened.
    pub fn accept_source(source: &str) -> AppResult<String> {
        let trimmed = source.trim();
        if trimmed.is_empty() {
            return Err(AppError::new(ErrorCode::ClipboardEmpty));
        }
        if trimmed.chars().count() > SOURCE_MAX_CHARS {
            return Err(AppError::new(ErrorCode::SourceTooLarge));
        }
        Ok(trimmed.to_string())
    }

    /// Opens the flow with a validated snapshot.
    ///
    /// `trusted` decides whether the preview is skipped — but the destination
    /// stays visible either way, and so does Cancel. Trusted mode buys one less
    /// click, not less visibility (AC-AAT-explain-02).
    ///
    /// `consent_granted` is tracked separately from `trusted`: a destination can
    /// be authorised without the user having asked to stop being shown the
    /// preview, and the preview reads differently in the two cases.
    pub fn opened(
        &mut self,
        source: String,
        destination: String,
        trusted: bool,
        consent_granted: bool,
    ) -> ExplainOpening {
        self.source = Some(source);
        self.destination = destination;
        self.trusted_mode = trusted;
        self.first_use = !consent_granted;
        self.transmitted = false;
        self.result = None;
        self.failure = None;
        self.acquiring = false;
        self.generation = self.generation.wrapping_add(1);

        if trusted {
            self.stage = ExplainStage::Generating;
            ExplainOpening::Sending
        } else {
            self.stage = ExplainStage::Preview;
            ExplainOpening::AwaitingConsent
        }
    }

    /// The user pressed Send on the preview.
    pub fn confirmed(&mut self) -> AppResult<u64> {
        if self.stage != ExplainStage::Preview {
            return Err(AppError::new(ErrorCode::InvalidTransition));
        }
        self.stage = ExplainStage::Generating;
        self.failure = None;
        Ok(self.generation)
    }

    /// Regenerate from Result or Failed, reusing the snapshot already in memory.
    /// The clipboard is not read a second time: the user asked to redo *this*
    /// text, and re-reading would silently swap it for whatever was copied since.
    pub fn regenerated(&mut self) -> AppResult<u64> {
        if !matches!(self.stage, ExplainStage::Result | ExplainStage::Failed) {
            return Err(AppError::new(ErrorCode::InvalidTransition));
        }
        if self.source.is_none() {
            return Err(AppError::new(ErrorCode::InvalidTransition));
        }
        self.generation = self.generation.wrapping_add(1);
        self.transmitted = false;
        self.result = None;
        self.failure = None;
        self.stage = ExplainStage::Generating;
        Ok(self.generation)
    }

    /// The source for the request currently in flight, if the generation still
    /// matches. `None` means the user moved on and nothing should be sent.
    pub fn source_for(&self, generation: u64) -> Option<String> {
        if generation != self.generation || self.stage != ExplainStage::Generating {
            return None;
        }
        self.source.clone()
    }

    /// Marks the point of no return. Called immediately before the request is
    /// handed to the transport, so a Cancel after this can be honest that the
    /// text is already gone.
    pub fn transmission_started(&mut self, generation: u64) {
        if generation == self.generation {
            self.transmitted = true;
        }
    }

    pub fn completed(&mut self, generation: u64, explanation: String, generated_by: String) {
        if generation != self.generation || self.stage != ExplainStage::Generating {
            tracing::info!(target: "explain", "a late answer arrived for a flow the user had left");
            return;
        }
        self.result = Some(ExplainResult {
            explanation,
            generated_by,
        });
        self.failure = None;
        self.stage = ExplainStage::Result;
    }

    /// A failure never touches the source: it stays in memory so Regenerate and
    /// Copy keep working, and no partial idea is written anywhere
    /// (AC-AAT-explain-05).
    pub fn failed(&mut self, generation: u64, error: &AppError) {
        if generation != self.generation || self.stage != ExplainStage::Generating {
            return;
        }
        self.failure = Some(ExplainFailure {
            code: error.code,
            message: error.message.clone(),
            transmitted: self.transmitted,
        });
        self.result = None;
        self.stage = ExplainStage::Failed;
    }

    /// True when Cancel is happening after the text already left the machine, so
    /// the caller can say so rather than implying a recall.
    pub fn cancel_leaves_data_sent(&self) -> bool {
        self.transmitted && self.stage == ExplainStage::Generating
    }

    pub fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.stage = ExplainStage::Idle;
        self.source = None;
        self.destination.clear();
        self.first_use = false;
        self.trusted_mode = false;
        self.transmitted = false;
        self.result = None;
        self.failure = None;
        self.acquiring = false;
    }

    /// The explanation currently on screen, for Copy and Save.
    pub fn explanation(&self) -> Option<&str> {
        self.result
            .as_ref()
            .map(|result| result.explanation.as_str())
    }

    pub fn result(&self) -> Option<&ExplainResult> {
        self.result.as_ref()
    }

    pub fn source(&self) -> Option<&str> {
        self.source.as_deref()
    }

    pub fn snapshot(&self) -> ExplainSnapshot {
        let source = self.source.as_deref().unwrap_or_default();
        let source_chars = source.chars().count();
        let preview_truncated = source_chars > PREVIEW_MAX_CHARS;
        let source_preview = if preview_truncated {
            source.chars().take(PREVIEW_MAX_CHARS).collect()
        } else {
            source.to_string()
        };

        ExplainSnapshot {
            stage: self.stage,
            source_preview,
            source_chars,
            preview_truncated,
            destination: self.destination.clone(),
            first_use: self.first_use,
            trusted_mode: self.trusted_mode,
            transmitted: self.transmitted,
            result: self.result.clone(),
            failure: self.failure.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(trusted: bool) -> ExplainFlow {
        let mut flow = ExplainFlow::new();
        flow.claim();
        flow.opened(
            "Texto copiado".into(),
            "api.exemplo.com · m".into(),
            trusted,
            trusted,
        );
        flow
    }

    #[test]
    fn an_empty_clipboard_is_refused_before_anything_opens() {
        assert_eq!(
            ExplainFlow::accept_source("   \n  ").unwrap_err().code,
            ErrorCode::ClipboardEmpty
        );
    }

    #[test]
    fn a_snapshot_above_the_ceiling_is_refused() {
        let huge = "á".repeat(SOURCE_MAX_CHARS + 1);
        assert_eq!(
            ExplainFlow::accept_source(&huge).unwrap_err().code,
            ErrorCode::SourceTooLarge
        );
        // Exactly at the ceiling is fine: the limit is inclusive.
        ExplainFlow::accept_source(&"á".repeat(SOURCE_MAX_CHARS)).unwrap();
    }

    #[test]
    fn a_first_use_stops_at_the_preview_and_sends_nothing() {
        let flow = opened(false);
        let snapshot = flow.snapshot();
        assert_eq!(snapshot.stage, ExplainStage::Preview);
        assert!(snapshot.first_use);
        assert!(!snapshot.transmitted);
        assert_eq!(snapshot.destination, "api.exemplo.com · m");
        assert_eq!(snapshot.source_preview, "Texto copiado");
    }

    #[test]
    fn trusted_mode_starts_sending_but_keeps_the_destination_visible() {
        let mut flow = ExplainFlow::new();
        flow.claim();
        let opening = flow.opened("Texto".into(), "api.exemplo.com · m".into(), true, true);

        assert_eq!(opening, ExplainOpening::Sending);
        let snapshot = flow.snapshot();
        assert_eq!(snapshot.stage, ExplainStage::Generating);
        assert!(snapshot.trusted_mode);
        assert!(!snapshot.first_use);
        assert_eq!(snapshot.destination, "api.exemplo.com · m");
    }

    #[test]
    fn the_preview_is_bounded_and_says_so() {
        let mut flow = ExplainFlow::new();
        flow.claim();
        flow.opened(
            "x".repeat(PREVIEW_MAX_CHARS + 500),
            "d".into(),
            false,
            false,
        );

        let snapshot = flow.snapshot();
        assert!(snapshot.preview_truncated);
        assert_eq!(snapshot.source_preview.chars().count(), PREVIEW_MAX_CHARS);
        assert_eq!(snapshot.source_chars, PREVIEW_MAX_CHARS + 500);
    }

    #[test]
    fn a_confirmed_preview_becomes_the_generation_that_may_send() {
        let mut flow = opened(false);
        let generation = flow.confirmed().unwrap();
        assert_eq!(flow.stage(), ExplainStage::Generating);
        assert_eq!(
            flow.source_for(generation).as_deref(),
            Some("Texto copiado")
        );
    }

    #[test]
    fn nothing_may_be_sent_from_the_preview_stage() {
        let flow = opened(false);
        // The generation exists, but the stage is not Generating: no source is
        // handed out, so a caller cannot send before the user confirms.
        assert!(flow.source_for(flow.generation()).is_none());
    }

    #[test]
    fn a_cancelled_request_cannot_paint_its_late_answer() {
        let mut flow = opened(true);
        let generation = flow.generation();
        flow.transmission_started(generation);
        assert!(flow.cancel_leaves_data_sent());

        flow.reset();
        flow.completed(generation, "explicação".into(), "provedor".into());

        assert_eq!(flow.stage(), ExplainStage::Idle);
        assert!(flow.snapshot().result.is_none());
    }

    #[test]
    fn a_late_failure_from_an_abandoned_request_is_dropped_too() {
        let mut flow = opened(true);
        let generation = flow.generation();
        flow.reset();
        flow.failed(generation, &AppError::new(ErrorCode::LlmTimeout));
        assert_eq!(flow.stage(), ExplainStage::Idle);
        assert!(flow.snapshot().failure.is_none());
    }

    #[test]
    fn a_failure_states_whether_the_text_had_already_been_sent() {
        let mut flow = opened(true);
        let generation = flow.generation();
        flow.transmission_started(generation);
        flow.failed(generation, &AppError::new(ErrorCode::LlmTimeout));

        let failure = flow.snapshot().failure.expect("failure recorded");
        assert_eq!(failure.code, ErrorCode::LlmTimeout);
        assert!(failure.transmitted);
        // The source survives, so Regenerate is a real offer.
        assert_eq!(flow.source(), Some("Texto copiado"));
    }

    #[test]
    fn a_failure_before_transmission_says_nothing_left_the_machine() {
        let mut flow = opened(false);
        let generation = flow.confirmed().unwrap();
        flow.failed(generation, &AppError::new(ErrorCode::LlmKeyMissing));

        let failure = flow.snapshot().failure.expect("failure recorded");
        assert!(!failure.transmitted);
    }

    #[test]
    fn regenerate_reuses_the_same_snapshot_under_a_new_generation() {
        let mut flow = opened(true);
        let first = flow.generation();
        flow.completed(first, "primeira".into(), "provedor".into());

        let second = flow.regenerated().unwrap();
        assert_ne!(first, second);
        assert_eq!(flow.source_for(second).as_deref(), Some("Texto copiado"));
        assert!(flow.snapshot().result.is_none());

        // The abandoned first answer can no longer land.
        flow.completed(first, "primeira".into(), "provedor".into());
        assert_eq!(flow.stage(), ExplainStage::Generating);
    }

    #[test]
    fn regenerate_is_refused_when_there_is_nothing_to_regenerate() {
        let mut flow = ExplainFlow::new();
        assert_eq!(
            flow.regenerated().unwrap_err().code,
            ErrorCode::InvalidTransition
        );
    }

    #[test]
    fn a_claim_owns_the_flow_before_the_clipboard_is_even_read() {
        let mut flow = ExplainFlow::new();
        assert!(!flow.is_active());
        flow.claim();
        assert!(flow.is_active());
        assert!(flow.is_working());

        flow.claim_failed();
        assert!(!flow.is_active());
    }

    #[test]
    fn reset_clears_the_snapshot_from_memory() {
        let mut flow = opened(false);
        flow.reset();
        assert!(flow.source().is_none());
        assert_eq!(flow.snapshot().source_chars, 0);
        assert!(flow.snapshot().destination.is_empty());
    }
}
