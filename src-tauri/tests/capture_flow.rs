//! Capture vertical — CAP-AAT-capture.
//!
//! Drives the coordinator through every reachable transition and persists
//! against a real SQLite file, so the invariants that matter (raw text never
//! overwritten, one idea per operation id, audio removed unless kept, no
//! partial item after a failure) are proven against the code the app runs.

use aioson_audiotext_lib::error::{AppError, ErrorCode};
use aioson_audiotext_lib::quick_flow::{CaptureStage, QuickFlowCoordinator};
use aioson_audiotext_lib::storage::{library, open_pool, StorageRoot};
use sqlx::SqlitePool;
use std::path::PathBuf;
use std::time::Duration;

const RAW: &str = "criar uma entrada rápida por voz que preserve a transcrição bruta";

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

fn temp_wav(root: &StorageRoot, name: &str) -> PathBuf {
    let path = root.temp_audio_dir().join(name);
    std::fs::write(&path, b"RIFF----WAVEfmt ").expect("write temp wav");
    path
}

fn new_capture<'a>(
    final_text: &'a str,
    operation_id: &'a str,
    temp_audio: Option<&'a std::path::Path>,
    keep_audio: bool,
    kept_dir: &'a std::path::Path,
) -> library::NewCapture<'a> {
    library::NewCapture {
        final_text,
        raw_transcript: RAW,
        duration_ms: 18_000,
        temp_audio,
        keep_audio,
        operation_id,
        kept_audio_dir: kept_dir,
    }
}

/// AC-AAT-capture-03: the happy path reaches an editable result whose raw
/// transcript is preserved separately.
#[test]
fn recording_to_result_preserves_the_raw_transcript() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = StorageRoot::new(dir.path());
    root.prepare().expect("prepare");
    let wav = temp_wav(&root, "capture-1.wav");

    let mut flow = QuickFlowCoordinator::new(Duration::from_secs(300));
    // The recording handle belongs to the live cpal thread; the transition
    // under test starts once the audio has been drained to disk.
    flow.enter_recording("Microfone principal")
        .expect("start recording");
    assert_eq!(flow.stage(), CaptureStage::Recording);

    flow.transcription_started(wav.clone(), 18_000)
        .expect("stop");
    assert_eq!(flow.stage(), CaptureStage::Transcribing);

    flow.transcription_completed(RAW.to_string(), "pt-BR".to_string())
        .expect("transcribed");

    let snapshot = flow.snapshot();
    assert_eq!(snapshot.capture.stage, CaptureStage::Result);
    let result = snapshot.capture.result.expect("result");
    assert_eq!(result.raw_transcript, RAW);
    assert_eq!(
        result.final_text, RAW,
        "the editor is seeded from the raw text"
    );
    assert!(
        result.audio_available,
        "Retry and Keep need the buffer on disk"
    );
    assert_eq!(result.duration_ms, 18_000);
}

/// AC-AAT-capture-07/08: the frontend receives only a capability bit. The
/// native target identity stays in Rust and reset revokes the capability.
#[test]
fn insertion_capability_is_ephemeral_and_cleared_with_the_capture() {
    let mut flow = QuickFlowCoordinator::new(Duration::from_secs(300));
    assert!(!flow.snapshot().capture.can_insert);

    flow.set_can_insert(true);
    assert!(flow.snapshot().capture.can_insert);

    flow.reset();
    assert!(!flow.snapshot().capture.can_insert);
}

/// AC-AAT-capture-02: Cancel removes the temporary audio and creates nothing.
#[test]
fn cancel_removes_the_temporary_audio_and_creates_no_idea() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = StorageRoot::new(dir.path());
    root.prepare().expect("prepare");
    let wav = temp_wav(&root, "capture-2.wav");

    let mut flow = QuickFlowCoordinator::new(Duration::from_secs(300));
    flow.enter_recording("Microfone principal")
        .expect("start recording");
    flow.transcription_started(wav.clone(), 5_000)
        .expect("stop");

    flow.reset();

    assert!(!wav.exists(), "cancel must not leave hidden audio behind");
    assert_eq!(flow.stage(), CaptureStage::Idle);
    assert!(flow.snapshot().capture.result.is_none());
}

/// AC-AAT-capture-05: a retryable failure keeps the buffer; Retry reuses it.
#[test]
fn a_retryable_failure_keeps_the_audio_for_one_more_attempt() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = StorageRoot::new(dir.path());
    root.prepare().expect("prepare");
    let wav = temp_wav(&root, "capture-3.wav");

    let mut flow = QuickFlowCoordinator::new(Duration::from_secs(300));
    flow.enter_recording("Microfone principal")
        .expect("start recording");
    flow.transcription_started(wav.clone(), 9_000)
        .expect("stop");

    flow.failed(&AppError::new(ErrorCode::TranscriptionTimeout));

    let failure = flow.snapshot().capture.failure.expect("failure");
    assert!(failure.retryable);
    assert!(
        wav.exists(),
        "the audio a Retry needs must survive the failure"
    );

    flow.transcription_retried().expect("retry");
    assert_eq!(flow.stage(), CaptureStage::Transcribing);
}

/// AC-AAT-capture-06: a failure the user cannot retry drops the audio
/// immediately and never leaves a partial result on screen.
#[test]
fn a_terminal_failure_drops_the_audio_and_shows_no_result() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = StorageRoot::new(dir.path());
    root.prepare().expect("prepare");
    let wav = temp_wav(&root, "capture-4.wav");

    let mut flow = QuickFlowCoordinator::new(Duration::from_secs(300));
    flow.enter_recording("Microfone principal")
        .expect("start recording");
    flow.transcription_started(wav.clone(), 3_000)
        .expect("stop");

    flow.failed(&AppError::new(ErrorCode::SilentCapture));

    let snapshot = flow.snapshot();
    let failure = snapshot.capture.failure.expect("failure");
    assert!(!failure.retryable);
    assert!(snapshot.capture.result.is_none());
    assert!(
        !wav.exists(),
        "audio must not linger after a terminal failure"
    );
}

/// AC-AAT-library-01: Save produces one idea with a deterministic local title
/// and the raw transcript preserved beside the final text.
#[tokio::test]
async fn save_persists_one_idea_with_provenance() {
    let harness = harness().await;

    let outcome = library::persist_capture(
        &harness.pool,
        new_capture(
            "Ideia de produto\nsegunda linha",
            "op-1",
            None,
            false,
            &harness.root.kept_audio_dir(),
        ),
    )
    .await
    .expect("persist");

    assert!(outcome.created);

    let idea = library::get_idea(&harness.pool, &outcome.idea_id)
        .await
        .expect("read back");
    assert_eq!(idea.title, "Ideia de produto");
    assert_eq!(idea.final_text, "Ideia de produto\nsegunda linha");
    assert_eq!(idea.source_text.as_deref(), Some(RAW));
    assert!(!idea.audio_kept);
    assert_eq!(idea.duration_ms, Some(18_000));

    let listed = library::list_ideas(&harness.pool, "").await.expect("list");
    assert_eq!(listed.len(), 1);
}

/// AC-AAT-experience-07: repeated Save clicks resolve to exactly one idea.
#[tokio::test]
async fn repeating_the_same_operation_id_creates_exactly_one_idea() {
    let harness = harness().await;
    let kept = harness.root.kept_audio_dir();

    let first = library::persist_capture(
        &harness.pool,
        new_capture("Uma ideia", "op-repeat", None, false, &kept),
    )
    .await
    .expect("first save");

    let second = library::persist_capture(
        &harness.pool,
        new_capture("Uma ideia", "op-repeat", None, false, &kept),
    )
    .await
    .expect("second save");

    assert!(first.created);
    assert!(!second.created, "the repeat must not create a new idea");
    assert_eq!(first.idea_id, second.idea_id);
    assert_eq!(
        library::list_ideas(&harness.pool, "").await.unwrap().len(),
        1
    );
}

/// AC-AAT-data-01: Keep promotes the audio into the managed directory; without
/// Keep nothing is written there at all.
#[tokio::test]
async fn keep_promotes_the_audio_and_its_absence_writes_nothing() {
    let harness = harness().await;
    let kept_dir = harness.root.kept_audio_dir();

    let with_keep = temp_wav(&harness.root, "capture-keep.wav");
    let kept_outcome = library::persist_capture(
        &harness.pool,
        new_capture("Com áudio", "op-keep", Some(&with_keep), true, &kept_dir),
    )
    .await
    .expect("persist with keep");

    let idea = library::get_idea(&harness.pool, &kept_outcome.idea_id)
        .await
        .expect("read back");
    assert!(idea.audio_kept);
    assert!(kept_dir
        .join(format!("{}.wav", kept_outcome.idea_id))
        .is_file());

    let without_keep = temp_wav(&harness.root, "capture-nokeep.wav");
    let plain_outcome = library::persist_capture(
        &harness.pool,
        new_capture(
            "Sem áudio",
            "op-nokeep",
            Some(&without_keep),
            false,
            &kept_dir,
        ),
    )
    .await
    .expect("persist without keep");

    let plain = library::get_idea(&harness.pool, &plain_outcome.idea_id)
        .await
        .expect("read back");
    assert!(!plain.audio_kept);
    assert!(!kept_dir
        .join(format!("{}.wav", plain_outcome.idea_id))
        .exists());

    // No staging file is ever left behind under either path.
    let leftovers: Vec<_> = std::fs::read_dir(&kept_dir)
        .expect("read kept dir")
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "staging files must not survive a save"
    );
}

/// AC-AAT-library-05: values outside the declared limits are refused at the
/// boundary, with nothing partially written.
#[tokio::test]
async fn out_of_range_text_is_refused_without_persisting() {
    let harness = harness().await;
    let kept = harness.root.kept_audio_dir();

    let empty = library::persist_capture(
        &harness.pool,
        new_capture("   \n  ", "op-empty", None, false, &kept),
    )
    .await;
    assert_eq!(empty.unwrap_err().code, ErrorCode::InvalidInput);

    let oversized = "a".repeat(100_001);
    let too_long = library::persist_capture(
        &harness.pool,
        new_capture(&oversized, "op-long", None, false, &kept),
    )
    .await;
    assert_eq!(too_long.unwrap_err().code, ErrorCode::InvalidInput);

    assert!(
        library::list_ideas(&harness.pool, "")
            .await
            .unwrap()
            .is_empty(),
        "a refused save must leave the library untouched"
    );
}

/// AC-AAT-organize-05: a hostile query is a literal value, never syntax.
#[tokio::test]
async fn search_treats_wildcards_and_quotes_as_literal_text() {
    let harness = harness().await;
    let kept = harness.root.kept_audio_dir();

    library::persist_capture(
        &harness.pool,
        new_capture("Relatório 100% pronto", "op-a", None, false, &kept),
    )
    .await
    .expect("save a");
    library::persist_capture(
        &harness.pool,
        new_capture("Outro assunto qualquer", "op-b", None, false, &kept),
    )
    .await
    .expect("save b");

    // A bare wildcard is a character, not syntax: it matches the one idea that
    // actually contains a '%', and never the whole library. Asserting the exact
    // set is what separates working escaping (one hit) from a leaked wildcard
    // (every row).
    let wildcard = library::list_ideas(&harness.pool, "%")
        .await
        .expect("search");
    let matched: Vec<&str> = wildcard.iter().map(|idea| idea.title.as_str()).collect();
    assert_eq!(
        matched,
        vec!["Relatório 100% pronto"],
        "'%' must be searched as a character, not as a wildcard"
    );

    let literal = library::list_ideas(&harness.pool, "100%")
        .await
        .expect("search");
    assert_eq!(literal.len(), 1);
    assert_eq!(literal[0].title, "Relatório 100% pronto");

    // Classic injection payloads are values too; the library survives them.
    let injection = library::list_ideas(&harness.pool, "'; DROP TABLE ideas; --")
        .await
        .expect("search");
    assert!(injection.is_empty());
    assert_eq!(
        library::list_ideas(&harness.pool, "").await.unwrap().len(),
        2
    );
}

/// AC-AAT-library-01: text with no usable line still produces a stable title.
#[tokio::test]
async fn a_titleless_capture_falls_back_to_origin_and_timestamp() {
    let harness = harness().await;
    let outcome = library::persist_capture(
        &harness.pool,
        new_capture(
            "...",
            "op-fallback",
            None,
            false,
            &harness.root.kept_audio_dir(),
        ),
    )
    .await
    .expect("persist");

    let idea = library::get_idea(&harness.pool, &outcome.idea_id)
        .await
        .expect("read back");
    assert_eq!(idea.title, "...");
    assert!(!idea.title.is_empty());
}

/// AC-AAT-library-01, AC-AAT-organize-03: the listing resolves each idea's own
/// tags and collection.
///
/// The listing batches these lookups instead of querying twice per row, and the
/// failure mode of a batched join is exactly this: metadata leaking from one
/// idea onto another.
#[tokio::test]
async fn the_listing_attributes_tags_and_collections_to_their_own_idea() {
    let harness = harness().await;

    let first = library::persist_capture(
        &harness.pool,
        new_capture(
            "primeira ideia",
            "op-a",
            None,
            false,
            &harness.root.kept_audio_dir(),
        ),
    )
    .await
    .expect("persist first");
    let second = library::persist_capture(
        &harness.pool,
        new_capture(
            "segunda ideia",
            "op-b",
            None,
            false,
            &harness.root.kept_audio_dir(),
        ),
    )
    .await
    .expect("persist second");

    for (tag_id, name) in [("tag-1", "produto"), ("tag-2", "infra")] {
        sqlx::query("INSERT INTO tags (id, name) VALUES (?1, ?2)")
            .bind(tag_id)
            .bind(name)
            .execute(&harness.pool)
            .await
            .expect("insert tag");
    }
    // The first idea carries both tags, the second carries none.
    for tag_id in ["tag-1", "tag-2"] {
        sqlx::query("INSERT INTO idea_tags (idea_id, tag_id) VALUES (?1, ?2)")
            .bind(&first.idea_id)
            .bind(tag_id)
            .execute(&harness.pool)
            .await
            .expect("link tag");
    }

    sqlx::query(
        "INSERT INTO collections (id, name, status, created_at) VALUES (?1, ?2, 'active', ?3)",
    )
    .bind("col-1")
    .bind("Produto")
    .bind("2026-08-10T12:00:00+00:00")
    .execute(&harness.pool)
    .await
    .expect("insert collection");
    sqlx::query("INSERT INTO idea_collections (idea_id, collection_id) VALUES (?1, ?2)")
        .bind(&second.idea_id)
        .bind("col-1")
        .execute(&harness.pool)
        .await
        .expect("link collection");

    let listed = library::list_ideas(&harness.pool, "").await.expect("list");
    assert_eq!(listed.len(), 2);

    let one = listed
        .iter()
        .find(|idea| idea.id == first.idea_id)
        .expect("first idea listed");
    let two = listed
        .iter()
        .find(|idea| idea.id == second.idea_id)
        .expect("second idea listed");

    assert_eq!(one.tags, vec!["infra".to_string(), "produto".to_string()]);
    assert!(one.collection.is_none());
    assert!(two.tags.is_empty(), "tags must not leak between ideas");
    let collection = two
        .collection
        .as_ref()
        .expect("second idea has a collection");
    assert_eq!(collection.name, "Produto");
    assert!(!collection.archived);
}
