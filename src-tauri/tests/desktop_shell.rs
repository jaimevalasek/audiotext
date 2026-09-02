//! Desktop shell contract — CAP-AAT-standalone.
//!
//! These exercise the parts of the shell that do not require a live window:
//! the single-flow guard both gestures share, accelerator validation, and the
//! storage root the installer must leave alone. Tray behaviour, real hotkey
//! registration and the second-launch focus are proven in
//! tests/e2e/desktop-shell.e2e.ts against the actual binary.

use aioson_audiotext_lib::quick_flow::{GestureOutcome, QuickFlowCoordinator, QuickFlowKind};
use aioson_audiotext_lib::state::{AppSettings, DEFAULT_CAPTURE_HOTKEY, DEFAULT_EXPLAIN_HOTKEY};
use aioson_audiotext_lib::storage::StorageRoot;
use std::time::Duration;

fn coordinator() -> QuickFlowCoordinator {
    QuickFlowCoordinator::new(Duration::from_secs(300))
}

/// AC-AAT-standalone-03: the shipped defaults are distinct and usable.
#[test]
fn shipped_accelerators_are_distinct() {
    let settings = AppSettings::default();
    assert_eq!(settings.capture_hotkey, DEFAULT_CAPTURE_HOTKEY);
    assert_eq!(settings.explain_hotkey, DEFAULT_EXPLAIN_HOTKEY);
    assert_ne!(settings.capture_hotkey, settings.explain_hotkey);
    settings.validate().expect("defaults must validate");
}

/// AC-AAT-standalone-03: a remap that collapses both gestures onto one
/// accelerator is refused before anything is registered or written.
#[test]
fn remapping_both_gestures_to_one_accelerator_is_refused() {
    let settings = AppSettings {
        capture_hotkey: "Ctrl+Alt+E".to_string(),
        explain_hotkey: "Ctrl+Alt+E".to_string(),
        ..AppSettings::default()
    };
    assert!(settings.validate().is_err());
}

/// AC-AAT-experience-07: repeating a gesture only surfaces the running job.
#[test]
fn repeating_the_capture_gesture_never_starts_a_second_job() {
    let mut flow = coordinator();
    assert_eq!(flow.request_capture(), GestureOutcome::Started);

    // Simulate the flow having taken ownership.
    flow.failed(&aioson_audiotext_lib::error::AppError::new(
        aioson_audiotext_lib::error::ErrorCode::TranscriptionFailed,
    ));

    assert_eq!(
        flow.request_capture(),
        GestureOutcome::AlreadyActive(QuickFlowKind::Capture)
    );
    let snapshot = flow.snapshot();
    assert_eq!(snapshot.active, Some(QuickFlowKind::Capture));
    assert!(
        snapshot.busy_reason.is_some(),
        "the user must be told why the gesture did nothing new"
    );
}

/// AC-AAT-experience-07: the other gesture reports the running job instead of
/// racing it.
#[test]
fn the_other_gesture_is_refused_while_a_capture_owns_the_coordinator() {
    let mut flow = coordinator();
    flow.failed(&aioson_audiotext_lib::error::AppError::new(
        aioson_audiotext_lib::error::ErrorCode::TranscriptionFailed,
    ));

    assert_eq!(
        flow.request_explain(),
        GestureOutcome::AlreadyActive(QuickFlowKind::Capture)
    );
    assert!(flow.snapshot().busy_reason.is_some());
}

/// AC-AAT-capture-01, AC-AAT-experience-07: opening the microphone takes real
/// time, and a second gesture inside that window must not reach the device.
///
/// The claim is what makes this true: before it existed, both gestures saw an
/// Idle coordinator and each opened its own recording, one of which had no
/// visible state at all.
#[test]
fn a_gesture_claims_the_coordinator_before_the_device_opens() {
    let mut flow = coordinator();
    assert_eq!(flow.request_capture(), GestureOutcome::Started);

    // The device has not opened yet, so no stage transition has happened.
    assert_eq!(
        flow.stage(),
        aioson_audiotext_lib::quick_flow::CaptureStage::Idle
    );
    assert!(!flow.is_idle(), "the coordinator must already be owned");
    assert_eq!(
        flow.request_capture(),
        GestureOutcome::AlreadyActive(QuickFlowKind::Capture)
    );
    assert_eq!(
        flow.request_explain(),
        GestureOutcome::AlreadyActive(QuickFlowKind::Capture)
    );
}

/// A microphone that never opened must not leave the app permanently busy.
#[test]
fn a_failed_device_returns_the_coordinator_to_idle() {
    let mut flow = coordinator();
    flow.request_capture();

    flow.acquisition_failed();
    flow.failed(&aioson_audiotext_lib::error::AppError::new(
        aioson_audiotext_lib::error::ErrorCode::MicrophoneUnavailable,
    ));
    flow.reset();

    assert!(flow.is_idle());
    assert_eq!(flow.request_capture(), GestureOutcome::Started);
}

/// AC-AAT-standalone-02: Exit must confirm while real work is running.
#[test]
fn exit_confirmation_is_required_only_while_work_is_in_progress() {
    let mut flow = coordinator();
    assert!(!flow.has_work_in_progress());

    flow.failed(&aioson_audiotext_lib::error::AppError::new(
        aioson_audiotext_lib::error::ErrorCode::TranscriptionFailed,
    ));
    // A failed card is not work in progress: nothing is recording or writing.
    assert!(!flow.has_work_in_progress());

    flow.reset();
    assert!(flow.is_idle());
}

/// AC-AAT-standalone-02: a capture that is still acquiring its device is work
/// in progress too — Exit must confirm rather than terminate silently.
#[test]
fn exit_confirms_while_a_gesture_is_still_acquiring_the_device() {
    let mut flow = coordinator();
    flow.request_capture();
    assert!(flow.has_work_in_progress());
}

/// AC-AAT-standalone-01: app data lives under one root, outside the install
/// directory, and startup clears leftover temporary audio.
#[test]
fn storage_root_is_prepared_and_temporary_audio_never_survives_a_restart() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = StorageRoot::new(dir.path().join("AudioText"));
    root.prepare().expect("storage root must be creatable");

    assert!(root.kept_audio_dir().is_dir());
    assert!(root.temp_audio_dir().is_dir());
    assert!(root.models_dir().is_dir());

    // A crash left a recording behind; the next launch must not keep it.
    let leftover = root.temp_audio_dir().join("capture-orphan.wav");
    std::fs::write(&leftover, b"RIFF").expect("write leftover");
    assert!(leftover.exists());

    root.purge_temp_audio();
    assert!(
        !leftover.exists(),
        "leftover capture audio must be removed at startup"
    );

    // Kept audio is a different directory and is never touched by the purge.
    let kept = root.kept_audio_dir().join("idea.wav");
    std::fs::write(&kept, b"RIFF").expect("write kept");
    root.purge_temp_audio();
    assert!(kept.exists(), "audio the user chose to keep must survive");
}

/// The database file sits inside the same root, so backup and uninstall have a
/// single answer about where user data lives.
#[test]
fn database_lives_inside_the_managed_root() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = StorageRoot::new(dir.path());
    assert!(root.database_path().starts_with(root.path()));
}
