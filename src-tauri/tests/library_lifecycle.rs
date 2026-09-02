//! Library vertical — CAP-AAT-library.
//!
//! Everything here runs against a real SQLite file and a real directory, because
//! the properties under test are exactly the ones a mock cannot have: that an
//! edit does not touch the raw transcript, that archiving keeps relations
//! intact, that permanent deletion removes the row, its relations *and* its
//! audio from the filesystem, and that a rejected value writes nothing at all.

use aioson_audiotext_lib::error::ErrorCode;
use aioson_audiotext_lib::storage::library::{
    self, IdeaOrigin, IdeaStatus, NewCapture, NewManualIdea,
};
use aioson_audiotext_lib::storage::{open_pool, StorageRoot};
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

fn temp_wav(root: &StorageRoot, name: &str) -> PathBuf {
    let path = root.temp_audio_dir().join(name);
    std::fs::write(&path, b"RIFF----WAVEfmt ").expect("write temp wav");
    path
}

/// A voice idea with kept audio, which is the only shape that has a file on
/// disk to prove anything about.
async fn voice_idea_with_audio(harness: &Harness, operation_id: &str) -> (String, PathBuf) {
    let wav = temp_wav(&harness.root, &format!("{operation_id}.wav"));
    let outcome = library::persist_capture(
        &harness.pool,
        NewCapture {
            final_text: "Ideia falada com áudio mantido",
            raw_transcript: "ideia falada com audio mantido",
            duration_ms: 12_000,
            temp_audio: Some(wav.as_path()),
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

async fn count_rows(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query(sql)
        .fetch_one(pool)
        .await
        .expect("count")
        .try_get::<i64, _>(0)
        .expect("count column")
}

// ---------------------------------------------------------------------------
// AC-AAT-library-01 — the third entry point
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_typed_idea_is_listed_with_its_own_origin() {
    let harness = harness().await;

    let outcome = library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: None,
            text: "Primeira linha vira título\nresto do texto",
            operation_id: "manual-1",
        },
    )
    .await
    .expect("create manual");
    assert!(outcome.created);

    let idea = library::get_idea(&harness.pool, &outcome.idea_id)
        .await
        .expect("detail");

    assert_eq!(idea.origin, IdeaOrigin::Manual);
    assert_eq!(idea.status, IdeaStatus::Active);
    assert_eq!(idea.title, "Primeira linha vira título");
    // Typed text has no separate source: nothing was transcribed and nothing was
    // copied, so the column stays empty instead of duplicating the text.
    assert_eq!(idea.source_text, None);
    assert!(!idea.audio_kept);

    let listed = library::list_ideas(&harness.pool, "")
        .await
        .expect("listing");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, outcome.idea_id);
}

#[tokio::test]
async fn a_given_title_wins_over_the_fallback() {
    let harness = harness().await;

    let outcome = library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: Some("  Título escolhido  "),
            text: "outra primeira linha",
            operation_id: "manual-2",
        },
    )
    .await
    .expect("create manual");

    let idea = library::get_idea(&harness.pool, &outcome.idea_id)
        .await
        .expect("detail");
    assert_eq!(idea.title, "Título escolhido");
}

/// A blank title is not an error: it means "derive it", the same as sending none.
#[tokio::test]
async fn a_blank_title_falls_back_instead_of_failing() {
    let harness = harness().await;

    let outcome = library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: Some("   "),
            text: "texto sem título",
            operation_id: "manual-3",
        },
    )
    .await
    .expect("create manual");

    let idea = library::get_idea(&harness.pool, &outcome.idea_id)
        .await
        .expect("detail");
    assert_eq!(idea.title, "texto sem título");
}

/// The same ledger the two quick flows use: a double-click is one idea.
#[tokio::test]
async fn repeating_the_operation_id_creates_exactly_one_idea() {
    let harness = harness().await;

    let first = library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: None,
            text: "ideia repetida",
            operation_id: "manual-dupe",
        },
    )
    .await
    .expect("first");

    let second = library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: None,
            text: "ideia repetida",
            operation_id: "manual-dupe",
        },
    )
    .await
    .expect("second");

    assert!(first.created);
    assert!(!second.created, "o segundo clique criou outra ideia");
    assert_eq!(first.idea_id, second.idea_id);
    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM ideas").await,
        1
    );
}

// ---------------------------------------------------------------------------
// AC-AAT-library-02 — editing without losing the record
// ---------------------------------------------------------------------------

#[tokio::test]
async fn an_edit_never_reaches_the_raw_transcript() {
    let harness = harness().await;
    let (idea_id, _) = voice_idea_with_audio(&harness, "voice-edit").await;

    let before = library::get_idea(&harness.pool, &idea_id)
        .await
        .expect("before");

    library::update_idea(
        &harness.pool,
        &idea_id,
        "Título editado",
        "Texto final reescrito pelo usuário",
    )
    .await
    .expect("update");

    let after = library::get_idea(&harness.pool, &idea_id)
        .await
        .expect("after");

    assert_eq!(after.title, "Título editado");
    assert_eq!(after.final_text, "Texto final reescrito pelo usuário");
    // The whole point: the transcript is what was said, and an edit is what the
    // user makes of it. They are two columns and they stay two columns.
    assert_eq!(after.source_text, before.source_text);
    assert_eq!(after.origin, before.origin);
    assert_eq!(after.created_at, before.created_at);
}

#[tokio::test]
async fn editing_an_unknown_idea_is_not_found() {
    let harness = harness().await;
    assert_eq!(
        library::update_idea(&harness.pool, "não-existe", "t", "x")
            .await
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
}

// ---------------------------------------------------------------------------
// AC-AAT-library-05 — a rejected value writes nothing
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_value_past_the_limit_leaves_the_row_untouched() {
    let harness = harness().await;
    let outcome = library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: Some("Original"),
            text: "texto original",
            operation_id: "manual-limits",
        },
    )
    .await
    .expect("create");

    for (title, text) in [
        ("á".repeat(201), "texto válido".to_string()),
        ("Título válido".to_string(), "a".repeat(100_001)),
        ("   ".to_string(), "texto válido".to_string()),
        ("Título válido".to_string(), "   ".to_string()),
    ] {
        let error = library::update_idea(&harness.pool, &outcome.idea_id, &title, &text)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(!error.message.is_empty(), "a recusa não explicou o limite");
    }

    // Every rejection above happened before the statement, so the row is exactly
    // as it was created.
    let idea = library::get_idea(&harness.pool, &outcome.idea_id)
        .await
        .expect("detail");
    assert_eq!(idea.title, "Original");
    assert_eq!(idea.final_text, "texto original");
}

#[tokio::test]
async fn an_oversized_manual_idea_is_refused_before_insert() {
    let harness = harness().await;

    let error = library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: None,
            text: &"a".repeat(100_001),
            operation_id: "manual-huge",
        },
    )
    .await
    .unwrap_err();

    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM ideas").await,
        0
    );
    // Not even the idempotency ledger was written: a refused idea leaves no
    // trace that would make a later retry look like a duplicate.
    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM persist_operations").await,
        0
    );
}

// ---------------------------------------------------------------------------
// AC-AAT-library-03 — archive, trash, restore, delete
// ---------------------------------------------------------------------------

#[tokio::test]
async fn archiving_takes_the_idea_out_of_focus_and_keeps_it_whole() {
    let harness = harness().await;
    let (idea_id, kept_audio) = voice_idea_with_audio(&harness, "voice-archive").await;

    library::set_status(&harness.pool, &idea_id, IdeaStatus::Archived)
        .await
        .expect("archive");

    assert!(library::list_ideas(&harness.pool, "")
        .await
        .expect("active listing")
        .is_empty());

    let archived = library::list_ideas_in(&harness.pool, "", IdeaStatus::Archived)
        .await
        .expect("archived listing");
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].id, idea_id);
    // Archiving is not a partial delete: the audio and the text are still there.
    assert!(kept_audio.exists());
    assert!(archived[0].audio_kept);

    library::set_status(&harness.pool, &idea_id, IdeaStatus::Active)
        .await
        .expect("restore");
    assert_eq!(
        library::list_ideas(&harness.pool, "")
            .await
            .expect("listing")
            .len(),
        1
    );
}

#[tokio::test]
async fn the_trash_is_recoverable() {
    let harness = harness().await;
    let (idea_id, kept_audio) = voice_idea_with_audio(&harness, "voice-trash").await;

    library::set_status(&harness.pool, &idea_id, IdeaStatus::Trashed)
        .await
        .expect("trash");

    assert!(library::list_ideas(&harness.pool, "")
        .await
        .expect("listing")
        .is_empty());
    assert_eq!(
        library::list_ideas_in(&harness.pool, "", IdeaStatus::Trashed)
            .await
            .expect("trash listing")
            .len(),
        1
    );
    // Nothing was deleted on the way to the trash.
    assert!(kept_audio.exists());

    library::set_status(&harness.pool, &idea_id, IdeaStatus::Active)
        .await
        .expect("restore");
    let restored = library::get_idea(&harness.pool, &idea_id)
        .await
        .expect("detail");
    assert_eq!(restored.status, IdeaStatus::Active);
    assert!(restored.audio_kept);
}

#[tokio::test]
async fn the_trash_does_not_lead_back_into_the_archive() {
    let harness = harness().await;
    let (idea_id, _) = voice_idea_with_audio(&harness, "voice-transition").await;

    library::set_status(&harness.pool, &idea_id, IdeaStatus::Trashed)
        .await
        .expect("trash");

    let error = library::set_status(&harness.pool, &idea_id, IdeaStatus::Archived)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidTransition);

    // The refused move left the state alone.
    let idea = library::get_idea(&harness.pool, &idea_id)
        .await
        .expect("detail");
    assert_eq!(idea.status, IdeaStatus::Trashed);
}

/// Asking for the state it is already in is a repeated click, not a failure.
#[tokio::test]
async fn archiving_twice_is_not_an_error() {
    let harness = harness().await;
    let (idea_id, _) = voice_idea_with_audio(&harness, "voice-twice").await;

    library::set_status(&harness.pool, &idea_id, IdeaStatus::Archived)
        .await
        .expect("first");
    library::set_status(&harness.pool, &idea_id, IdeaStatus::Archived)
        .await
        .expect("second");

    let idea = library::get_idea(&harness.pool, &idea_id)
        .await
        .expect("detail");
    assert_eq!(idea.status, IdeaStatus::Archived);
}

#[tokio::test]
async fn permanent_deletion_removes_the_row_its_relations_and_its_audio() {
    let harness = harness().await;
    let (idea_id, kept_audio) = voice_idea_with_audio(&harness, "voice-delete").await;

    // Give it a collection and a tag, so the cascade has something to prove.
    sqlx::query("INSERT INTO collections (id, name, created_at) VALUES ('col-1', 'Produto', ?1)")
        .bind("2026-08-10T00:00:00Z")
        .execute(&harness.pool)
        .await
        .expect("collection");
    sqlx::query("INSERT INTO idea_collections (idea_id, collection_id) VALUES (?1, 'col-1')")
        .bind(idea_id.as_str())
        .execute(&harness.pool)
        .await
        .expect("idea_collections");
    sqlx::query("INSERT INTO tags (id, name) VALUES ('tag-1', 'urgente')")
        .execute(&harness.pool)
        .await
        .expect("tag");
    sqlx::query("INSERT INTO idea_tags (idea_id, tag_id) VALUES (?1, 'tag-1')")
        .bind(idea_id.as_str())
        .execute(&harness.pool)
        .await
        .expect("idea_tags");

    library::set_status(&harness.pool, &idea_id, IdeaStatus::Trashed)
        .await
        .expect("trash");
    library::delete_permanently(&harness.pool, &idea_id, &harness.root.kept_audio_dir())
        .await
        .expect("delete");

    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM ideas").await,
        0
    );
    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM idea_collections").await,
        0
    );
    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM idea_tags").await,
        0
    );
    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM persist_operations").await,
        0
    );
    // The collection itself survives: deleting an idea is not deleting the
    // collection it happened to be in.
    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM collections").await,
        1
    );

    // The file is the part no database assertion can cover.
    assert!(
        !kept_audio.exists(),
        "o áudio mantido sobreviveu à exclusão definitiva"
    );

    assert_eq!(
        library::get_idea(&harness.pool, &idea_id)
            .await
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
}

/// Permanent deletion is reachable only from the trash. An active idea cannot be
/// erased by a single mistaken call.
#[tokio::test]
async fn an_active_idea_cannot_be_deleted_outright() {
    let harness = harness().await;
    let (idea_id, kept_audio) = voice_idea_with_audio(&harness, "voice-direct").await;

    let error =
        library::delete_permanently(&harness.pool, &idea_id, &harness.root.kept_audio_dir())
            .await
            .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidTransition);

    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM ideas").await,
        1
    );
    assert!(kept_audio.exists());
}

/// An idea whose audio was already gone still deletes: a missing file is the
/// desired end state, not a failure to report.
#[tokio::test]
async fn a_missing_audio_file_does_not_block_deletion() {
    let harness = harness().await;
    let (idea_id, kept_audio) = voice_idea_with_audio(&harness, "voice-missing").await;

    std::fs::remove_file(&kept_audio).expect("remove audio behind the app's back");

    library::set_status(&harness.pool, &idea_id, IdeaStatus::Trashed)
        .await
        .expect("trash");
    library::delete_permanently(&harness.pool, &idea_id, &harness.root.kept_audio_dir())
        .await
        .expect("delete");

    assert_eq!(
        count_rows(&harness.pool, "SELECT COUNT(*) FROM ideas").await,
        0
    );
}

// ---------------------------------------------------------------------------
// AC-AAT-organize-01 / AC-AAT-organize-05 — search stays inside one status
// ---------------------------------------------------------------------------

#[tokio::test]
async fn search_does_not_leak_across_statuses() {
    let harness = harness().await;

    for (index, text) in ["relatório ativo", "relatório arquivado"]
        .iter()
        .enumerate()
    {
        let outcome = library::create_manual_idea(
            &harness.pool,
            NewManualIdea {
                title: None,
                text,
                operation_id: &format!("search-{index}"),
            },
        )
        .await
        .expect("create");

        if index == 1 {
            library::set_status(&harness.pool, &outcome.idea_id, IdeaStatus::Archived)
                .await
                .expect("archive");
        }
    }

    let active = library::list_ideas(&harness.pool, "relatório")
        .await
        .expect("active search");
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].title, "relatório ativo");

    let archived = library::list_ideas_in(&harness.pool, "relatório", IdeaStatus::Archived)
        .await
        .expect("archived search");
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].title, "relatório arquivado");
}
