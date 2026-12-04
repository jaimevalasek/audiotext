//! The quick flow coordinator.
//!
//! Exactly one quick flow may own the app at a time. Every gesture — tray item,
//! global hotkey, titlebar button — goes through here, so repeating a gesture
//! can only bring the current job forward and the other gesture can only report
//! what is already running (AC-AAT-experience-07).
//!
//! The state machine is deliberately free of I/O: `lib.rs` performs the audio
//! and provider work and reports results back through these transitions, which
//! is what lets `tests/capture_flow.rs` exercise every path without a
//! microphone or a model.

use crate::audio_capture::CaptureHandle;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::explain::{ExplainFlow, ExplainSnapshot};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum QuickFlowKind {
    Capture,
    Explain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureStage {
    Idle,
    Recording,
    Transcribing,
    Result,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureFailure {
    pub code: ErrorCode,
    pub message: String,
    /// True while the temporary audio is still on disk for a Retry.
    pub retryable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureResult {
    pub raw_transcript: String,
    pub final_text: String,
    pub duration_ms: u64,
    pub language: String,
    pub audio_available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSnapshot {
    pub stage: CaptureStage,
    pub elapsed_ms: u64,
    pub level: f32,
    pub device_name: Option<String>,
    pub max_seconds: u64,
    /// Whether Rust retained a validated external text target for this capture.
    /// Native identifiers never cross the Tauri boundary.
    pub can_insert: bool,
    pub result: Option<CaptureResult>,
    pub failure: Option<CaptureFailure>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickFlowSnapshot {
    pub active: Option<QuickFlowKind>,
    pub capture: CaptureSnapshot,
    pub explain: ExplainSnapshot,
    pub busy_reason: Option<String>,
}

/// Outcome of asking for a flow that may already be running.
#[derive(Debug, PartialEq, Eq)]
pub enum GestureOutcome {
    /// The caller must now start the actual recording.
    Started,
    /// A flow already owns the coordinator; the window was brought forward.
    AlreadyActive(QuickFlowKind),
}

pub struct QuickFlowCoordinator {
    stage: CaptureStage,
    /// True between accepting a gesture and owning the audio thread. Opening a
    /// WASAPI device takes long enough that a second gesture would otherwise
    /// find `Idle` and start a parallel recording (AC-AAT-experience-07).
    acquiring: bool,
    /// Live recording. Present only while `stage == Recording`.
    handle: Option<CaptureHandle>,
    /// Temporary WAV kept while Retry is reachable.
    temp_wav: Option<PathBuf>,
    device_name: Option<String>,
    elapsed_ms: u64,
    level: f32,
    duration_ms: u64,
    result: Option<CaptureResult>,
    failure: Option<CaptureFailure>,
    /// Set while a persistence is in flight, so Exit can warn about it.
    saving: bool,
    /// Fired by `reset`. A transcription in flight waits on it so Cancel ends
    /// the sidecar instead of letting it finish into a flow that has moved on —
    /// where its late text could land on the next job's Transcribing stage.
    cancel: Arc<Notify>,
    /// Projection only. The native target itself belongs to
    /// `text_insertion::InsertionCoordinator` in `AppState`.
    can_insert: bool,
    max_capture: Duration,
    busy_reason: Option<String>,
    /// The other quick flow. It lives inside the coordinator rather than beside
    /// it so there is one lock and one answer to "is anything running" — two
    /// independent machines would eventually disagree, and the disagreement is
    /// exactly the parallel job AC-AAT-experience-07 forbids.
    pub explain: ExplainFlow,
}

impl QuickFlowCoordinator {
    pub fn new(max_capture: Duration) -> Self {
        Self {
            stage: CaptureStage::Idle,
            acquiring: false,
            handle: None,
            temp_wav: None,
            device_name: None,
            elapsed_ms: 0,
            level: 0.0,
            duration_ms: 0,
            result: None,
            failure: None,
            saving: false,
            cancel: Arc::new(Notify::new()),
            can_insert: false,
            max_capture,
            busy_reason: None,
            explain: ExplainFlow::new(),
        }
    }

    pub fn max_capture(&self) -> Duration {
        self.max_capture
    }

    pub fn stage(&self) -> CaptureStage {
        self.stage
    }

    pub fn is_idle(&self) -> bool {
        self.capture_is_idle() && !self.explain.is_active()
    }

    fn capture_is_idle(&self) -> bool {
        self.stage == CaptureStage::Idle && !self.saving && !self.acquiring
    }

    /// True when a recording is running, a save is mid-flight or a request is
    /// out — the cases where Exit must confirm before terminating.
    pub fn has_work_in_progress(&self) -> bool {
        matches!(
            self.stage,
            CaptureStage::Recording | CaptureStage::Transcribing
        ) || self.saving
            || self.acquiring
            || self.explain.is_working()
    }

    /// Capture wins the tie by construction: it can only be non-idle if it
    /// claimed the coordinator first, and a claim refuses the other gesture.
    pub fn active(&self) -> Option<QuickFlowKind> {
        if !self.capture_is_idle() {
            return Some(QuickFlowKind::Capture);
        }
        if self.explain.is_active() {
            return Some(QuickFlowKind::Explain);
        }
        None
    }

    pub fn temp_wav(&self) -> Option<&PathBuf> {
        self.temp_wav.as_ref()
    }

    /// The signal `reset` fires. Register on it (`Notified::enable`) before
    /// checking the stage, under the same lock, or a reset in between is missed.
    pub fn cancel_signal(&self) -> Arc<Notify> {
        Arc::clone(&self.cancel)
    }

    /// True once the live recording hit the declared ceiling on its own. The
    /// watchdog polls this instead of a counter the coordinator would have to
    /// be fed, so the five-minute limit cannot silently stop being enforced
    /// (AC-AAT-capture-02).
    pub fn recording_reached_limit(&self) -> bool {
        self.handle
            .as_ref()
            .is_some_and(|handle| handle.reached_limit())
    }

    /// True once the device disappeared under a running recording. Surfacing it
    /// while the overlay is open is the difference between an honest error and
    /// a Recording state for a microphone that is gone (AC-AAT-capture-06).
    pub fn recording_device_lost(&self) -> bool {
        self.handle
            .as_ref()
            .is_some_and(|handle| handle.device_lost())
    }

    /// Asks to open the capture flow. Never starts a second job.
    pub fn request_capture(&mut self) -> GestureOutcome {
        if let Some(active) = self.active() {
            self.busy_reason = Some(match active {
                QuickFlowKind::Capture => {
                    "A captura em andamento foi trazida para frente.".to_string()
                }
                QuickFlowKind::Explain => {
                    "Uma explicação está em andamento. Conclua ou cancele antes de gravar."
                        .to_string()
                }
            });
            return GestureOutcome::AlreadyActive(active);
        }
        // Claimed here, not when the device finally opens: the gap between the
        // two is exactly where a second gesture used to slip through.
        self.acquiring = true;
        self.busy_reason = None;
        GestureOutcome::Started
    }

    /// Releases a claim that never became a recording, so a failed device does
    /// not leave the coordinator permanently busy.
    pub fn acquisition_failed(&mut self) {
        self.acquiring = false;
    }

    /// Asks to open the explain flow. Never starts a second job.
    pub fn request_explain(&mut self) -> GestureOutcome {
        if let Some(active) = self.active() {
            self.busy_reason = Some(match active {
                QuickFlowKind::Capture => {
                    "Uma captura está em andamento. Conclua ou cancele antes de explicar o clipboard."
                        .to_string()
                }
                QuickFlowKind::Explain => {
                    "A explicação em andamento foi trazida para frente.".to_string()
                }
            });
            return GestureOutcome::AlreadyActive(active);
        }
        // Claimed before the clipboard is read, for the same reason the capture
        // side claims before the device opens.
        self.explain.claim();
        self.busy_reason = None;
        GestureOutcome::Started
    }

    /// Idle -> Recording, taking ownership of the live cpal thread.
    ///
    /// A handle that loses the transition is aborted here rather than dropped:
    /// relying on `Drop` alone would leave the reason invisible in the log.
    pub fn recording_started(&mut self, handle: CaptureHandle) -> AppResult<()> {
        let device_name = handle.device_name().to_string();
        if let Err(error) = self.enter_recording(&device_name) {
            tracing::warn!(
                target: "capture",
                "a second capture reached an owned coordinator; closing its device"
            );
            handle.abort();
            return Err(error);
        }
        self.handle = Some(handle);
        Ok(())
    }

    /// Idle -> Recording as a pure state change, without owning the audio
    /// thread. `recording_started` is the production entry point; this is
    /// separated out so the machine can be driven end to end without a
    /// microphone.
    pub fn enter_recording(&mut self, device_name: &str) -> AppResult<()> {
        if self.stage != CaptureStage::Idle {
            return Err(AppError::new(ErrorCode::InvalidTransition));
        }
        self.device_name = Some(device_name.to_string());
        self.stage = CaptureStage::Recording;
        self.acquiring = false;
        self.elapsed_ms = 0;
        self.level = 0.0;
        self.result = None;
        self.failure = None;
        self.busy_reason = None;
        Ok(())
    }

    /// Takes the live handle so the caller can stop and drain it.
    pub fn take_handle(&mut self) -> Option<CaptureHandle> {
        self.handle.take()
    }

    /// Recording -> Transcribing.
    pub fn transcription_started(&mut self, wav: PathBuf, duration_ms: u64) -> AppResult<()> {
        if self.stage != CaptureStage::Recording {
            return Err(AppError::new(ErrorCode::InvalidTransition));
        }
        self.temp_wav = Some(wav);
        self.duration_ms = duration_ms;
        self.elapsed_ms = duration_ms;
        self.level = 0.0;
        self.stage = CaptureStage::Transcribing;
        Ok(())
    }

    /// Claimed Idle -> Transcribing, for a file dropped on the window.
    ///
    /// A file has no recording stage: the claim `request_capture` took goes
    /// straight to the sidecar with audio that is already on disk. Requiring the
    /// claim means a reset during decoding (Exit) refuses the late transition
    /// instead of reopening a flow the user already closed.
    pub fn import_started(&mut self, wav: PathBuf, duration_ms: u64) -> AppResult<()> {
        if self.stage != CaptureStage::Idle || !self.acquiring {
            return Err(AppError::new(ErrorCode::InvalidTransition));
        }
        self.acquiring = false;
        self.device_name = None;
        self.result = None;
        self.failure = None;
        self.busy_reason = None;
        self.temp_wav = Some(wav);
        self.duration_ms = duration_ms;
        self.elapsed_ms = duration_ms;
        self.level = 0.0;
        self.stage = CaptureStage::Transcribing;
        Ok(())
    }

    /// Retry reuses the audio still on disk: Failed -> Transcribing.
    pub fn transcription_retried(&mut self) -> AppResult<()> {
        if self.stage != CaptureStage::Failed {
            return Err(AppError::new(ErrorCode::InvalidTransition));
        }
        if self.temp_wav.as_ref().map(|path| path.exists()) != Some(true) {
            return Err(AppError::with_message(
                ErrorCode::TranscriptionFailed,
                "O áudio temporário não está mais disponível para uma nova tentativa.",
            ));
        }
        self.failure = None;
        self.stage = CaptureStage::Transcribing;
        Ok(())
    }

    /// Transcribing -> Result.
    pub fn transcription_completed(
        &mut self,
        raw_transcript: String,
        language: String,
    ) -> AppResult<()> {
        if self.stage != CaptureStage::Transcribing {
            return Err(AppError::new(ErrorCode::InvalidTransition));
        }
        self.result = Some(CaptureResult {
            final_text: raw_transcript.clone(),
            raw_transcript,
            duration_ms: self.duration_ms,
            language,
            audio_available: self.temp_wav.as_ref().is_some_and(|path| path.exists()),
        });
        self.failure = None;
        self.stage = CaptureStage::Result;
        Ok(())
    }

    /// Any stage -> Failed. The audio is removed unless the error is one the
    /// user can retry against the same recording.
    pub fn failed(&mut self, error: &AppError) {
        let retryable =
            error.code.keeps_audio() && self.temp_wav.as_ref().is_some_and(|path| path.exists());
        if !retryable {
            self.discard_temp_audio();
        }
        self.failure = Some(CaptureFailure {
            code: error.code,
            message: error.message.clone(),
            retryable,
        });
        self.result = None;
        self.handle = None;
        self.acquiring = false;
        self.level = 0.0;
        self.stage = CaptureStage::Failed;
    }

    pub fn saving_started(&mut self) -> AppResult<()> {
        if self.stage != CaptureStage::Result {
            return Err(AppError::new(ErrorCode::InvalidTransition));
        }
        self.saving = true;
        Ok(())
    }

    pub fn saving_finished(&mut self) {
        self.saving = false;
    }

    pub fn set_can_insert(&mut self, can_insert: bool) {
        self.can_insert = can_insert;
    }

    /// Returns the whole coordinator to Idle and removes every temporary trace:
    /// the capture's audio and the explain flow's clipboard snapshot. Cancel,
    /// Discard, closing a result and app exit all land here.
    ///
    /// Both flows are cleared rather than only the caller's, because "return to
    /// idle" has to mean the same thing to Exit as it does to Cancel — and only
    /// one of the two can ever be active anyway.
    pub fn reset(&mut self) {
        self.cancel.notify_waiters();
        self.explain.reset();
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
        self.discard_temp_audio();
        self.stage = CaptureStage::Idle;
        self.acquiring = false;
        self.device_name = None;
        self.elapsed_ms = 0;
        self.level = 0.0;
        self.duration_ms = 0;
        self.result = None;
        self.failure = None;
        self.saving = false;
        self.can_insert = false;
        self.busy_reason = None;
    }

    /// Physically removes the temporary WAV. Failure to delete is logged and the
    /// path is kept so a later reset tries again — it is never reported as
    /// removed when it was not.
    pub fn discard_temp_audio(&mut self) {
        let Some(path) = self.temp_wav.clone() else {
            return;
        };
        if !path.exists() {
            self.temp_wav = None;
            return;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => {
                self.temp_wav = None;
            }
            Err(error) => {
                tracing::warn!(
                    target: "capture",
                    kind = ?error.kind(),
                    "temporary audio could not be removed yet"
                );
            }
        }
    }

    pub fn snapshot(&self) -> QuickFlowSnapshot {
        // While a recording is live the clock and the level come from the audio
        // thread itself. Mirroring them into the coordinator would mean the
        // snapshot could silently drift from the device that is actually open.
        let (elapsed_ms, level) = match self.handle.as_ref() {
            Some(handle) if self.stage == CaptureStage::Recording => {
                (handle.elapsed().as_millis() as u64, handle.level())
            }
            _ => (self.elapsed_ms, self.level),
        };

        QuickFlowSnapshot {
            active: self.active(),
            capture: CaptureSnapshot {
                stage: self.stage,
                elapsed_ms,
                level,
                device_name: self.device_name.clone(),
                max_seconds: self.max_capture.as_secs(),
                can_insert: self.can_insert,
                result: self.result.clone(),
                failure: self.failure.clone(),
            },
            explain: self.explain.snapshot(),
            busy_reason: self.busy_reason.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coordinator() -> QuickFlowCoordinator {
        QuickFlowCoordinator::new(Duration::from_secs(300))
    }

    /// An idle coordinator reports no active flow, and accepting a gesture
    /// immediately makes it active — the claim is what stops a second gesture
    /// from opening a parallel recording (AC-AAT-experience-07).
    #[test]
    fn an_accepted_gesture_makes_the_coordinator_active_at_once() {
        let mut flow = coordinator();
        assert!(flow.is_idle());
        assert!(flow.snapshot().active.is_none());

        assert_eq!(flow.request_capture(), GestureOutcome::Started);
        assert_eq!(flow.snapshot().active, Some(QuickFlowKind::Capture));
    }

    #[test]
    fn transitions_require_their_predecessor() {
        let mut flow = coordinator();
        // Transcription cannot start without a recording behind it.
        assert_eq!(
            flow.transcription_started(PathBuf::from("a.wav"), 10)
                .unwrap_err()
                .code,
            ErrorCode::InvalidTransition
        );
        assert_eq!(
            flow.transcription_completed("x".into(), "pt".into())
                .unwrap_err()
                .code,
            ErrorCode::InvalidTransition
        );
        assert_eq!(
            flow.saving_started().unwrap_err().code,
            ErrorCode::InvalidTransition
        );
    }

    #[test]
    fn failure_without_audio_is_not_retryable() {
        let mut flow = coordinator();
        flow.failed(&AppError::new(ErrorCode::MicrophonePermissionDenied));

        let snapshot = flow.snapshot();
        assert_eq!(snapshot.capture.stage, CaptureStage::Failed);
        let failure = snapshot.capture.failure.expect("failure recorded");
        assert!(!failure.retryable);
        assert!(snapshot.capture.result.is_none());
    }

    #[test]
    fn reset_returns_to_idle_and_clears_the_result() {
        let mut flow = coordinator();
        flow.failed(&AppError::new(ErrorCode::TranscriptionFailed));
        flow.reset();

        let snapshot = flow.snapshot();
        assert_eq!(snapshot.capture.stage, CaptureStage::Idle);
        assert!(snapshot.capture.failure.is_none());
        assert!(snapshot.capture.result.is_none());
        assert!(snapshot.active.is_none());
        assert!(flow.is_idle());
    }

    #[test]
    fn retry_without_audio_on_disk_is_refused() {
        let mut flow = coordinator();
        flow.failed(&AppError::new(ErrorCode::TranscriptionFailed));
        assert_eq!(
            flow.transcription_retried().unwrap_err().code,
            ErrorCode::TranscriptionFailed
        );
    }

    #[test]
    fn an_idle_coordinator_reports_no_clock_or_level() {
        let flow = coordinator();
        let snapshot = flow.snapshot();
        assert_eq!(snapshot.capture.elapsed_ms, 0);
        assert_eq!(snapshot.capture.level, 0.0);
    }

    // AC-AAT-experience-07: the claim is taken when the gesture is accepted, not
    // when the device finishes opening, so a second gesture in that window is
    // refused instead of starting a parallel recording.
    #[test]
    fn a_claimed_gesture_refuses_a_second_capture_before_the_device_opens() {
        let mut flow = coordinator();
        assert_eq!(flow.request_capture(), GestureOutcome::Started);

        // The device has not opened yet: stage is still Idle.
        assert_eq!(flow.stage(), CaptureStage::Idle);
        assert!(!flow.is_idle());
        assert_eq!(
            flow.request_capture(),
            GestureOutcome::AlreadyActive(QuickFlowKind::Capture)
        );
        assert_eq!(
            flow.request_explain(),
            GestureOutcome::AlreadyActive(QuickFlowKind::Capture)
        );
        assert!(flow.snapshot().busy_reason.is_some());
        assert!(flow.has_work_in_progress());
    }

    #[test]
    fn a_failed_acquisition_releases_the_claim() {
        let mut flow = coordinator();
        assert_eq!(flow.request_capture(), GestureOutcome::Started);

        flow.acquisition_failed();
        assert!(flow.is_idle());
        assert_eq!(flow.request_capture(), GestureOutcome::Started);
    }

    #[test]
    fn a_device_failure_after_a_claim_returns_the_coordinator_to_idle() {
        let mut flow = coordinator();
        flow.request_capture();
        flow.failed(&AppError::new(ErrorCode::MicrophoneUnavailable));
        assert_eq!(flow.stage(), CaptureStage::Failed);

        flow.reset();
        assert!(flow.is_idle());
        assert!(flow.snapshot().active.is_none());
    }

    /// The mirror of the capture case: once the explain gesture is accepted, the
    /// recording gesture can only report the running job (AC-AAT-experience-07).
    #[test]
    fn an_explain_claim_refuses_a_capture_and_a_second_explain() {
        let mut flow = coordinator();
        assert_eq!(flow.request_explain(), GestureOutcome::Started);
        assert_eq!(flow.snapshot().active, Some(QuickFlowKind::Explain));

        assert_eq!(
            flow.request_capture(),
            GestureOutcome::AlreadyActive(QuickFlowKind::Explain)
        );
        assert_eq!(
            flow.request_explain(),
            GestureOutcome::AlreadyActive(QuickFlowKind::Explain)
        );
        assert!(flow.snapshot().busy_reason.is_some());
        assert!(flow.has_work_in_progress());
    }

    #[test]
    fn resetting_the_coordinator_clears_the_explain_flow_too() {
        let mut flow = coordinator();
        flow.request_explain();
        flow.explain
            .opened("Texto".into(), "destino".into(), false, false);

        flow.reset();
        assert!(flow.is_idle());
        assert!(flow.snapshot().active.is_none());
        assert_eq!(
            flow.snapshot().explain.stage,
            crate::explain::ExplainStage::Idle
        );
        assert!(flow.explain.source().is_none());
    }

    #[test]
    fn a_claimed_import_goes_straight_to_transcribing() {
        let mut flow = coordinator();
        assert_eq!(flow.request_capture(), GestureOutcome::Started);

        flow.import_started(PathBuf::from("import.wav"), 90_000)
            .unwrap();

        let snapshot = flow.snapshot();
        assert_eq!(snapshot.capture.stage, CaptureStage::Transcribing);
        assert_eq!(snapshot.capture.elapsed_ms, 90_000);
        assert!(snapshot.capture.device_name.is_none());
        assert_eq!(snapshot.active, Some(QuickFlowKind::Capture));
        // The claim was consumed by the transition, not leaked beside it.
        assert_eq!(
            flow.request_capture(),
            GestureOutcome::AlreadyActive(QuickFlowKind::Capture)
        );

        flow.transcription_completed("texto do arquivo".into(), "pt".into())
            .unwrap();
        let result = flow.snapshot().capture.result.expect("result");
        assert_eq!(result.duration_ms, 90_000);
        assert_eq!(result.final_text, "texto do arquivo");
    }

    #[test]
    fn an_import_needs_the_claim_and_an_idle_flow() {
        let mut flow = coordinator();
        // No claim: a drop that lost the race to Exit must not reopen the flow.
        assert_eq!(
            flow.import_started(PathBuf::from("a.wav"), 10)
                .unwrap_err()
                .code,
            ErrorCode::InvalidTransition
        );

        flow.enter_recording("Microfone de teste").unwrap();
        assert_eq!(
            flow.import_started(PathBuf::from("a.wav"), 10)
                .unwrap_err()
                .code,
            ErrorCode::InvalidTransition
        );
    }

    #[test]
    fn reset_wakes_a_transcription_waiting_on_the_cancel_signal() {
        use std::future::Future;

        let mut flow = coordinator();
        let signal = flow.cancel_signal();
        let notified = signal.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();

        flow.reset();

        // `enable` registered the waiter, so the wake is already recorded.
        let waker = std::task::Waker::noop();
        let mut context = std::task::Context::from_waker(waker);
        assert!(notified.as_mut().poll(&mut context).is_ready());
    }

    #[test]
    fn a_live_recording_reports_no_limit_and_no_loss_without_a_handle() {
        let mut flow = coordinator();
        flow.enter_recording("Microfone de teste").unwrap();
        assert!(!flow.recording_reached_limit());
        assert!(!flow.recording_device_lost());
    }
}
