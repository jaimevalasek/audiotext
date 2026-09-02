//! Export and restore — AC-AAT-data-03 and AC-AAT-data-04.
//!
//! Two real libraries on disk, and real ZIP files between them. The properties
//! under test are the ones a mock cannot have: that the package contains
//! exactly what it should and nothing else, that a hostile package never gets
//! to write, and that a refused restore leaves both the rows and the bytes as
//! they were.

use aioson_audiotext_lib::error::ErrorCode;
use aioson_audiotext_lib::storage::backup::{
    self, BackupCounts, BackupLibrary, LIBRARY_ENTRY, MANIFEST_ENTRY,
};
use aioson_audiotext_lib::storage::library::{self, IdeaStatus, NewCapture, NewManualIdea};
use aioson_audiotext_lib::storage::{open_pool, StorageRoot};
use sqlx::SqlitePool;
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

async fn manual(harness: &Harness, operation_id: &str, text: &str) -> String {
    library::create_manual_idea(
        &harness.pool,
        NewManualIdea {
            title: None,
            text,
            operation_id,
        },
    )
    .await
    .expect("create manual idea")
    .idea_id
}

/// A voice idea whose audio the user chose to keep — the only shape with a file
/// in the package.
async fn voice_with_audio(harness: &Harness, operation_id: &str) -> String {
    let temp = harness
        .root
        .temp_audio_dir()
        .join(format!("{operation_id}.wav"));
    std::fs::write(&temp, b"RIFF----WAVEfmt este e o audio").expect("write temp wav");

    library::persist_capture(
        &harness.pool,
        NewCapture {
            final_text: "Ideia falada com áudio mantido",
            raw_transcript: "ideia falada com audio mantido",
            duration_ms: 4_000,
            temp_audio: Some(temp.as_path()),
            keep_audio: true,
            operation_id,
            kept_audio_dir: &harness.root.kept_audio_dir(),
        },
    )
    .await
    .expect("persist capture")
    .idea_id
}

fn package_path(harness: &Harness, name: &str) -> PathBuf {
    harness.root.exports_dir().join(name)
}

// ---------------------------------------------------------------------------
// AC-AAT-data-03 — the package
// ---------------------------------------------------------------------------

#[tokio::test]
async fn the_package_holds_the_library_and_nothing_else() {
    let source = harness().await;
    manual(&source, "op-1", "Ideia escrita").await;
    voice_with_audio(&source, "op-2").await;
    let collection = library::create_collection(&source.pool, "Produto")
        .await
        .expect("create collection");
    let idea = manual(&source, "op-3", "Ideia com coleção").await;
    library::assign_collection(&source.pool, &idea, Some(&collection.id))
        .await
        .expect("assign");
    library::set_idea_tags(&source.pool, &idea, &["fiscal".to_string()])
        .await
        .expect("tags");

    let export = backup::export(&source.pool, &source.root)
        .await
        .expect("export");
    assert_eq!(export.counts.ideas, 3);
    assert_eq!(export.counts.collections, 1);
    assert_eq!(export.counts.audio, 1);

    let file = std::fs::File::open(&export.path).expect("open package");
    let mut archive = zip::ZipArchive::new(file).expect("read package");

    let mut names: Vec<String> = (0..archive.len())
        .map(|index| archive.by_index(index).expect("entry").name().to_string())
        .collect();
    names.sort();

    // Exactly the allowlisted entries: no settings, no keys, no models, no logs.
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names.contains(&MANIFEST_ENTRY.to_string()), "{names:?}");
    assert!(names.contains(&LIBRARY_ENTRY.to_string()), "{names:?}");
    assert!(
        names
            .iter()
            .any(|name| name.starts_with("audio/") && name.ends_with(".wav")),
        "{names:?}"
    );

    let mut raw = String::new();
    {
        use std::io::Read;
        archive
            .by_name(LIBRARY_ENTRY)
            .expect("library entry")
            .read_to_string(&mut raw)
            .expect("read library");
    }
    let lowered = raw.to_lowercase();
    for forbidden in [
        "apikey",
        "api_key",
        "secret",
        "token",
        "password",
        "endpoint",
        "trustedmode",
        "consent",
        "hotkey",
        "capturehotkey",
    ] {
        assert!(
            !lowered.contains(forbidden),
            "o pacote mencionou {forbidden}"
        );
    }

    let library: BackupLibrary = serde_json::from_str(&raw).expect("parse library");
    assert_eq!(library.ideas.len(), 3);
    assert_eq!(library.collections.len(), 1);
    let filed = library
        .ideas
        .iter()
        .find(|item| item.id == idea)
        .expect("idea in package");
    assert_eq!(filed.collection_id.as_deref(), Some(collection.id.as_str()));
    assert_eq!(filed.tags, vec!["fiscal".to_string()]);
}

/// Archived and trashed ideas travel too: both are recoverable states, and a
/// backup that dropped the trash would turn a restore into a deletion.
#[tokio::test]
async fn every_lifecycle_state_is_in_the_package() {
    let source = harness().await;
    let archived = manual(&source, "op-1", "Arquivada").await;
    let trashed = manual(&source, "op-2", "Na lixeira").await;
    library::set_status(&source.pool, &archived, IdeaStatus::Archived)
        .await
        .expect("archive");
    library::set_status(&source.pool, &trashed, IdeaStatus::Trashed)
        .await
        .expect("trash");

    let export = backup::export(&source.pool, &source.root)
        .await
        .expect("export");
    assert_eq!(export.counts.ideas, 2);

    let target = harness().await;
    let outcome = backup::restore(
        &target.pool,
        &target.root,
        std::path::Path::new(&export.path),
    )
    .await
    .expect("restore");
    assert_eq!(outcome.ideas_added, 2);

    assert_eq!(
        library::get_idea(&target.pool, &archived)
            .await
            .expect("archived idea")
            .status,
        IdeaStatus::Archived
    );
    assert_eq!(
        library::get_idea(&target.pool, &trashed)
            .await
            .expect("trashed idea")
            .status,
        IdeaStatus::Trashed
    );
}

// ---------------------------------------------------------------------------
// AC-AAT-data-04 — restore
// ---------------------------------------------------------------------------

#[tokio::test]
async fn an_empty_library_is_reproduced_by_a_restore() {
    let source = harness().await;
    let voice = voice_with_audio(&source, "op-1").await;
    let written = manual(&source, "op-2", "Ideia escrita\ncom segunda linha").await;
    let collection = library::create_collection(&source.pool, "Produto")
        .await
        .expect("collection");
    library::assign_collection(&source.pool, &written, Some(&collection.id))
        .await
        .expect("assign");
    library::set_idea_tags(&source.pool, &written, &["fiscal".to_string()])
        .await
        .expect("tags");

    let export = backup::export(&source.pool, &source.root)
        .await
        .expect("export");

    let target = harness().await;
    let outcome = backup::restore(
        &target.pool,
        &target.root,
        std::path::Path::new(&export.path),
    )
    .await
    .expect("restore");

    assert_eq!(outcome.ideas_added, 2);
    assert_eq!(outcome.ideas_identical, 0);
    assert!(outcome.conflicts.is_empty());
    assert_eq!(outcome.collections_added, 1);
    assert_eq!(outcome.audio_restored, 1);

    let restored = library::get_idea(&target.pool, &written)
        .await
        .expect("restored idea");
    assert_eq!(restored.tags, vec!["fiscal".to_string()]);
    assert_eq!(restored.collection.expect("collection").name, "Produto");

    // The audio came with it, byte for byte.
    let kept = target.root.kept_audio_dir().join(format!("{voice}.wav"));
    assert!(kept.exists(), "o áudio mantido não foi restaurado");
    assert_eq!(
        std::fs::read(kept).expect("read restored audio"),
        b"RIFF----WAVEfmt este e o audio"
    );
}

/// The three outcomes AC-AAT-data-04 names, in one restore.
#[tokio::test]
async fn a_restore_adds_new_ids_skips_identical_ones_and_reports_divergent_ones() {
    let source = harness().await;
    let identical = manual(&source, "op-1", "Igual nos dois lados").await;
    let divergent = manual(&source, "op-2", "Texto do pacote").await;
    let novel = manual(&source, "op-3", "Só existe no pacote").await;

    let export = backup::export(&source.pool, &source.root)
        .await
        .expect("export");

    // The target already holds two of the three: one identical, one edited.
    let target = harness().await;
    backup::restore(
        &target.pool,
        &target.root,
        std::path::Path::new(&export.path),
    )
    .await
    .expect("seed restore");
    // Removed straight through SQL: the point is a target that never had this
    // idea, not an exercise of the deletion path, which has its own suite.
    sqlx::query("DELETE FROM ideas WHERE id = ?1")
        .bind(novel.as_str())
        .execute(&target.pool)
        .await
        .expect("remove the third from the target");
    library::update_idea(
        &target.pool,
        &divergent,
        "Outro título",
        "Texto local diferente",
    )
    .await
    .expect("edit locally");

    let outcome = backup::restore(
        &target.pool,
        &target.root,
        std::path::Path::new(&export.path),
    )
    .await
    .expect("restore");

    assert_eq!(outcome.ideas_added, 1, "a ideia nova não foi adicionada");
    assert_eq!(outcome.ideas_identical, 1, "a ideia igual não foi ignorada");
    assert_eq!(outcome.conflicts, vec![divergent.clone()]);

    // The divergent row was reported, never overwritten.
    let local = library::get_idea(&target.pool, &divergent)
        .await
        .expect("divergent idea");
    assert_eq!(local.final_text, "Texto local diferente");
    assert_eq!(local.title, "Outro título");

    // And the identical one was left exactly as it was.
    assert_eq!(
        library::get_idea(&target.pool, &identical)
            .await
            .expect("identical idea")
            .final_text,
        "Igual nos dois lados"
    );
}

/// A restore must not overwrite bytes that are already on disk.
#[tokio::test]
async fn a_restore_never_overwrites_existing_audio() {
    let source = harness().await;
    let voice = voice_with_audio(&source, "op-1").await;
    let export = backup::export(&source.pool, &source.root)
        .await
        .expect("export");

    let target = harness().await;
    backup::restore(
        &target.pool,
        &target.root,
        std::path::Path::new(&export.path),
    )
    .await
    .expect("first restore");

    let kept = target.root.kept_audio_dir().join(format!("{voice}.wav"));
    std::fs::write(&kept, b"bytes que o usuario ja tinha").expect("replace audio");

    let outcome = backup::restore(
        &target.pool,
        &target.root,
        std::path::Path::new(&export.path),
    )
    .await
    .expect("second restore");

    assert_eq!(outcome.ideas_added, 0);
    assert_eq!(outcome.audio_restored, 0);
    assert_eq!(
        std::fs::read(&kept).expect("read audio"),
        b"bytes que o usuario ja tinha"
    );
}

// ---------------------------------------------------------------------------
// Hostile packages
// ---------------------------------------------------------------------------

fn hostile_package(harness: &Harness, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
    let path = package_path(harness, name);
    std::fs::create_dir_all(harness.root.exports_dir()).expect("exports dir");
    let owned: Vec<(String, Vec<u8>)> = entries
        .iter()
        .map(|(name, bytes)| ((*name).to_string(), bytes.to_vec()))
        .collect();
    backup::write_package(&path, &owned).expect("write hostile package");
    path
}

fn empty_library_bytes() -> Vec<u8> {
    serde_json::to_vec(&BackupLibrary::default()).expect("encode library")
}

#[tokio::test]
async fn a_package_that_tries_to_escape_the_directory_is_refused() {
    let target = harness().await;
    manual(&target, "op-1", "Ideia que precisa sobreviver").await;

    let hostile = hostile_package(
        &target,
        "traversal.zip",
        &[
            (
                MANIFEST_ENTRY,
                &backup::manifest_bytes(BackupCounts::default()),
            ),
            (LIBRARY_ENTRY, &empty_library_bytes()),
            ("../../fora.wav", b"nao deveria ser escrito"),
        ],
    );

    let error = backup::restore(&target.pool, &target.root, &hostile)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert!(
        error.message.contains("Nada foi restaurado"),
        "{}",
        error.message
    );

    // Nothing was written anywhere, and the library is intact.
    assert!(!target.root.path().join("fora.wav").exists());
    assert_eq!(
        library::list_ideas(&target.pool, "")
            .await
            .expect("list")
            .len(),
        1
    );
}

#[tokio::test]
async fn a_package_with_an_unexpected_file_is_refused_whole() {
    let target = harness().await;
    let hostile = hostile_package(
        &target,
        "extra.zip",
        &[
            (
                MANIFEST_ENTRY,
                &backup::manifest_bytes(BackupCounts::default()),
            ),
            (LIBRARY_ENTRY, &empty_library_bytes()),
            ("settings.json", br#"{"llm":{"apiKey":"sk-roubada"}}"#),
        ],
    );

    assert_eq!(
        backup::restore(&target.pool, &target.root, &hostile)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
}

#[tokio::test]
async fn a_package_from_somewhere_else_is_refused_by_its_manifest() {
    let target = harness().await;

    for (name, manifest) in [
        ("outro-formato.zip", br#"{"format":"outro-app","version":1,"exportedAt":"x","counts":{"ideas":0,"collections":0,"audio":0}}"#.as_slice()),
        ("versao-futura.zip", br#"{"format":"aioson-audiotext-backup","version":99,"exportedAt":"x","counts":{"ideas":0,"collections":0,"audio":0}}"#.as_slice()),
    ] {
        let hostile = hostile_package(
            &target,
            name,
            &[(MANIFEST_ENTRY, manifest), (LIBRARY_ENTRY, &empty_library_bytes())],
        );
        let error = backup::restore(&target.pool, &target.root, &hostile)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{name}");
    }
}

#[tokio::test]
async fn a_package_without_a_manifest_or_a_library_is_refused() {
    let target = harness().await;

    let no_manifest = hostile_package(
        &target,
        "sem-manifesto.zip",
        &[(LIBRARY_ENTRY, &empty_library_bytes())],
    );
    assert!(backup::restore(&target.pool, &target.root, &no_manifest)
        .await
        .is_err());

    let no_library = hostile_package(
        &target,
        "sem-biblioteca.zip",
        &[(
            MANIFEST_ENTRY,
            &backup::manifest_bytes(BackupCounts::default()),
        )],
    );
    assert!(backup::restore(&target.pool, &target.root, &no_library)
        .await
        .is_err());
}

#[tokio::test]
async fn a_corrupted_or_missing_package_is_reported_rather_than_applied() {
    let target = harness().await;

    let corrupted = package_path(&target, "corrompido.zip");
    std::fs::create_dir_all(target.root.exports_dir()).expect("exports dir");
    std::fs::write(&corrupted, b"isto nao e um zip").expect("write");
    assert_eq!(
        backup::restore(&target.pool, &target.root, &corrupted)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );

    let missing = package_path(&target, "nao-existe.zip");
    assert_eq!(
        backup::restore(&target.pool, &target.root, &missing)
            .await
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
}

/// A package that passes the name checks but carries a value the library would
/// refuse must be rejected before anything is written — including the audio,
/// which is staged before the transaction.
#[tokio::test]
async fn a_package_with_an_invalid_record_writes_nothing_at_all() {
    let source = harness().await;
    voice_with_audio(&source, "op-1").await;
    let export = backup::export(&source.pool, &source.root)
        .await
        .expect("export");

    // Take the real package apart and put an impossible title back in.
    let mut library: BackupLibrary = {
        use std::io::Read;
        let file = std::fs::File::open(&export.path).expect("open");
        let mut archive = zip::ZipArchive::new(file).expect("read");
        let mut raw = String::new();
        archive
            .by_name(LIBRARY_ENTRY)
            .expect("library")
            .read_to_string(&mut raw)
            .expect("read library");
        serde_json::from_str(&raw).expect("parse")
    };
    library.ideas[0].title = "t".repeat(500);

    let target = harness().await;
    let broken = hostile_package(
        &target,
        "invalido.zip",
        &[
            (
                MANIFEST_ENTRY,
                &backup::manifest_bytes(BackupCounts::default()),
            ),
            (
                LIBRARY_ENTRY,
                &serde_json::to_vec(&library).expect("encode"),
            ),
        ],
    );

    assert_eq!(
        backup::restore(&target.pool, &target.root, &broken)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );

    assert!(library::list_ideas(&target.pool, "")
        .await
        .expect("list")
        .is_empty());
    let kept = std::fs::read_dir(target.root.kept_audio_dir())
        .expect("read audio dir")
        .count();
    assert_eq!(kept, 0, "um arquivo de áudio sobrou de um restore recusado");
}
