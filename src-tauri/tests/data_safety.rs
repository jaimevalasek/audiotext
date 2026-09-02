//! Retention, deletion and the local log — AC-AAT-data-01, -02, -05 and -06.
//!
//! Against a real SQLite file and a real directory. The branch that decides
//! whether a deletion may report success is exercised here for real: a directory
//! standing where the `.wav` should be makes `remove_file` fail with something
//! that is not `NotFound`, deterministically and without needing a Windows lock.

use aioson_audiotext_lib::error::ErrorCode;
use aioson_audiotext_lib::observability::{Event, EventKind, EventLog};
use aioson_audiotext_lib::storage::library::{self, IdeaStatus, NewCapture, NewManualIdea};
use aioson_audiotext_lib::storage::{audio, open_pool, StorageRoot};
use sqlx::{Row, SqlitePool};
use std::path::PathBuf;

struct Harness {
    _dir: tempfile::TempDir,
    root: StorageRoot,
    pool: SqlitePool,
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = StorageRoot::new(dir.path().join("AudioText"));
    root.prepare().expect("prepare storage");
    let pool = open_pool(&root.database_path()).await.expect("open pool");
    Harness {
        _dir: dir,
        root,
        pool,
    }
}

/// A voice idea with kept audio, and the path of the file it produced.
async fn kept_idea(harness: &Harness, operation_id: &str) -> (String, PathBuf) {
    let temp = harness
        .root
        .temp_audio_dir()
        .join(format!("{operation_id}.wav"));
    std::fs::write(&temp, b"RIFF----WAVEfmt ").expect("write temp wav");

    let outcome = library::persist_capture(
        &harness.pool,
        NewCapture {
            final_text: "Ideia falada com áudio mantido",
            raw_transcript: "ideia falada com audio mantido",
            duration_ms: 5_000,
            temp_audio: Some(temp.as_path()),
            keep_audio: true,
            operation_id,
            kept_audio_dir: &harness.root.kept_audio_dir(),
        },
    )
    .await
    .expect("persist capture");

    let kept = harness
        .root
        .kept_audio_dir()
        .join(format!("{}.wav", outcome.idea_id));
    assert!(kept.exists(), "o áudio mantido não foi promovido");
    (outcome.idea_id, kept)
}

// ---------------------------------------------------------------------------
// AC-AAT-data-01 — Keep is opt-in and reversible
// ---------------------------------------------------------------------------

#[tokio::test]
async fn saving_without_keep_leaves_no_audio_behind() {
    let harness = harness().await;
    let temp = harness.root.temp_audio_dir().join("descartada.wav");
    std::fs::write(&temp, b"RIFF").expect("write temp wav");

    let outcome = library::persist_capture(
        &harness.pool,
        NewCapture {
            final_text: "Ideia sem áudio mantido",
            raw_transcript: "ideia sem audio mantido",
            duration_ms: 3_000,
            temp_audio: Some(temp.as_path()),
            keep_audio: false,
            operation_id: "op-1",
            kept_audio_dir: &harness.root.kept_audio_dir(),
        },
    )
    .await
    .expect("persist");

    assert_eq!(
        std::fs::read_dir(harness.root.kept_audio_dir())
            .expect("read audio dir")
            .count(),
        0
    );
    assert!(
        !library::get_idea(&harness.pool, &outcome.idea_id)
            .await
            .expect("detail")
            .audio_kept
    );
}

#[tokio::test]
async fn removing_keep_deletes_the_file_and_keeps_the_text() {
    let harness = harness().await;
    let (idea, kept) = kept_idea(&harness, "op-1").await;

    library::remove_kept_audio(&harness.pool, &idea, &harness.root.kept_audio_dir())
        .await
        .expect("remove keep");

    assert!(!kept.exists(), "o arquivo continuou no disco");
    let detail = library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail");
    assert!(!detail.audio_kept);
    assert_eq!(detail.final_text, "Ideia falada com áudio mantido");
    assert_eq!(
        detail.source_text.as_deref(),
        Some("ideia falada com audio mantido")
    );
}

/// Asking for a state the idea is already in is a repeated click, not an error.
#[tokio::test]
async fn removing_keep_from_an_idea_without_audio_is_success() {
    let harness = harness().await;
    let idea = library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: None,
            text: "Ideia escrita",
            operation_id: "op-1",
        },
    )
    .await
    .expect("create")
    .idea_id;

    library::remove_kept_audio(&harness.pool, &idea, &harness.root.kept_audio_dir())
        .await
        .expect("remove keep");
}

// ---------------------------------------------------------------------------
// AC-AAT-data-06 — the recovery branch
// ---------------------------------------------------------------------------

/// The branch that decides whether the app may report success over audio that
/// is still on disk. Raised by QA as N-02.
#[tokio::test]
async fn a_removal_that_fails_preserves_the_idea_and_the_association() {
    let harness = harness().await;
    let (idea, kept) = kept_idea(&harness, "op-1").await;

    // A directory where the file should be: `remove_file` fails with something
    // that is not `NotFound`, without depending on a Windows lock.
    std::fs::remove_file(&kept).expect("remove the real file");
    std::fs::create_dir(&kept).expect("occupy the path");

    let error = library::remove_kept_audio(&harness.pool, &idea, &harness.root.kept_audio_dir())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::StorageWriteFailed);
    assert!(
        error.message.contains("continua intacta"),
        "{}",
        error.message
    );

    // The idea survived whole, and it still says it has audio — the app did not
    // claim a removal it could not perform.
    let detail = library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail");
    assert!(detail.audio_kept);
    assert_eq!(detail.final_text, "Ideia falada com áudio mantido");
}

#[tokio::test]
async fn a_permanent_deletion_that_cannot_remove_the_audio_keeps_the_row() {
    let harness = harness().await;
    let (idea, kept) = kept_idea(&harness, "op-1").await;
    library::set_status(&harness.pool, &idea, IdeaStatus::Trashed)
        .await
        .expect("trash");

    std::fs::remove_file(&kept).expect("remove the real file");
    std::fs::create_dir(&kept).expect("occupy the path");

    let error = library::delete_permanently(&harness.pool, &idea, &harness.root.kept_audio_dir())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::StorageWriteFailed);

    // The row is still in the trash: nothing was deleted over a file that is
    // still there.
    assert_eq!(
        library::get_idea(&harness.pool, &idea)
            .await
            .expect("detail")
            .status,
        IdeaStatus::Trashed
    );
}

#[tokio::test]
async fn playback_reads_the_kept_file_and_reports_a_missing_one() {
    let harness = harness().await;
    let (idea, kept) = kept_idea(&harness, "op-1").await;
    let kept_dir = harness.root.kept_audio_dir();

    let filename = library::kept_audio_filename(&harness.pool, &idea)
        .await
        .expect("filename")
        .expect("idea keeps audio");
    assert_eq!(
        audio::read_kept(&kept_dir, &filename).expect("read"),
        b"RIFF----WAVEfmt "
    );

    // A file removed behind the app's back is `NotFound`, which is what lets the
    // command clear the column instead of leaving the row claiming an audio that
    // does not exist.
    std::fs::remove_file(&kept).expect("remove");
    let error = audio::read_kept(&kept_dir, &filename).unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);

    library::clear_audio_filename(&harness.pool, &idea)
        .await
        .expect("clear");
    assert!(
        !library::get_idea(&harness.pool, &idea)
            .await
            .expect("detail")
            .audio_kept
    );
}

// ---------------------------------------------------------------------------
// AC-AAT-data-05 — no partial state
// ---------------------------------------------------------------------------

/// A repeated Save is one idea and one ledger row, whichever path it took.
#[tokio::test]
async fn a_repeated_save_produces_exactly_one_idea() {
    let harness = harness().await;
    let temp = harness.root.temp_audio_dir().join("op.wav");
    let kept_audio_dir = harness.root.kept_audio_dir();
    std::fs::write(&temp, b"RIFF").expect("write temp wav");

    let capture = || NewCapture {
        final_text: "Ideia salva duas vezes",
        raw_transcript: "ideia salva duas vezes",
        duration_ms: 1_000,
        temp_audio: Some(temp.as_path()),
        keep_audio: true,
        operation_id: "op-repetida",
        kept_audio_dir: &kept_audio_dir,
    };

    let first = library::persist_capture(&harness.pool, capture())
        .await
        .expect("first save");
    let second = library::persist_capture(&harness.pool, capture())
        .await
        .expect("second save");

    assert!(first.created);
    assert!(!second.created, "o segundo clique criou outra ideia");
    assert_eq!(first.idea_id, second.idea_id);

    let count: i64 = sqlx::query("SELECT COUNT(*) FROM ideas")
        .fetch_one(&harness.pool)
        .await
        .expect("count")
        .try_get(0)
        .expect("column");
    assert_eq!(count, 1);

    // And exactly one audio file, not two.
    assert_eq!(
        std::fs::read_dir(harness.root.kept_audio_dir())
            .expect("read audio dir")
            .filter_map(Result::ok)
            .filter(
                |entry| entry.path().extension().and_then(|value| value.to_str()) == Some("wav")
            )
            .count(),
        1
    );
}

/// A refused edit writes nothing: the row is exactly what it was.
#[tokio::test]
async fn a_refused_edit_leaves_the_previous_row_whole() {
    let harness = harness().await;
    let idea = library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: Some("Título original"),
            text: "Texto original",
            operation_id: "op-1",
        },
    )
    .await
    .expect("create")
    .idea_id;

    let error = library::update_idea(&harness.pool, &idea, &"t".repeat(201), "texto novo")
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);

    let detail = library::get_idea(&harness.pool, &idea)
        .await
        .expect("detail");
    assert_eq!(detail.title, "Título original");
    assert_eq!(detail.final_text, "Texto original");
}

// ---------------------------------------------------------------------------
// AC-AAT-data-02 — the log records states, never content
// ---------------------------------------------------------------------------

#[tokio::test]
async fn the_log_never_carries_the_content_of_a_session() {
    let harness = harness().await;
    let log = EventLog::new(&harness.root.logs_dir());

    // A session's worth of events, including failures.
    log.record(Event::ok(EventKind::CaptureStarted));
    log.record(Event::ok(EventKind::TranscriptionCompleted).with_duration(4_200));
    log.record(Event::ok(EventKind::IdeaPersisted).with_items(1));
    log.record(Event::failed(
        EventKind::ExplainCompleted,
        ErrorCode::LlmUnauthorized,
    ));
    log.record(
        Event::ok(EventKind::ExportCompleted)
            .with_bytes(51_200)
            .with_items(3),
    );

    let raw = std::fs::read_to_string(log.path()).expect("read log");

    // The words a user's content would bring with it.
    for forbidden in [
        "Ideia falada",
        "clipboard",
        "sk-",
        "Bearer",
        "audio/",
        "C:\\",
        ".wav",
    ] {
        assert!(!raw.contains(forbidden), "o log mencionou {forbidden}");
    }

    // What it does carry: states, codes and numbers.
    assert!(
        raw.contains("transcription_completed ok duration_ms=4200"),
        "{raw}"
    );
    assert!(
        raw.contains("explain_completed failed code=llm_unauthorized"),
        "{raw}"
    );
    assert!(
        raw.contains("export_completed ok bytes=51200 items=3"),
        "{raw}"
    );
}
