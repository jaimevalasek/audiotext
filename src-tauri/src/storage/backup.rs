//! Export and restore of the local library (AC-AAT-data-03, AC-AAT-data-04).
//!
//! The package is a plain ZIP holding two JSON documents and the kept audio. It
//! is deliberately readable: the user can open it and see exactly what they are
//! about to hand to someone, which is the only honest way to warn that a copy
//! does not follow later deletions.
//!
//! What it never holds is as much of the contract as what it does: no API key,
//! no provider destination, no consent, no accelerators, no downloaded models,
//! no logs and no caches. That is enforced by construction — the writer names
//! every entry it creates and reads from exactly three tables.
//!
//! Restore treats the package as hostile, because a package is a file that
//! arrived from somewhere. Names, sizes, counts and the declared version are all
//! checked *before* anything is written, nothing lands outside the managed
//! directory, an existing row is never overwritten, and a failure at any point
//! leaves the previous library and the previous bytes exactly as they were.

use crate::error::{AppError, AppResult, ErrorCode};
use crate::storage::library::{
    CollectionStatus, IdeaOrigin, IdeaStatus, COLLECTION_NAME_MAX, MAX_TAGS_PER_IDEA, TAG_NAME_MAX,
    TEXT_MAX_CHARS, TITLE_MAX_CHARS,
};
use crate::storage::transactions::{write_atomic, StagedFiles};
use crate::storage::{audio, StorageRoot};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Identifies our own packages. A ZIP that does not say this is not refused for
/// being malformed — it is refused for being something else entirely.
pub const FORMAT: &str = "aioson-audiotext-backup";
pub const FORMAT_VERSION: u32 = 1;

pub const MANIFEST_ENTRY: &str = "manifest.json";
pub const LIBRARY_ENTRY: &str = "library.json";
const AUDIO_PREFIX: &str = "audio/";

/// Limits applied to a package before anything is read into memory.
pub const MAX_ENTRIES: usize = 5_000;
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
pub const MAX_LIBRARY_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const MAX_IDEAS: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub format: String,
    pub version: u32,
    pub exported_at: String,
    pub counts: BackupCounts,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCounts {
    pub ideas: usize,
    pub collections: usize,
    pub audio: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCollection {
    pub id: String,
    pub name: String,
    pub status: CollectionStatus,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupIdea {
    pub id: String,
    pub title: String,
    pub final_text: String,
    pub source_text: Option<String>,
    pub origin: IdeaOrigin,
    pub status: IdeaStatus,
    pub created_at: String,
    pub updated_at: String,
    pub duration_ms: Option<i64>,
    pub generated_by: Option<String>,
    pub generated_at: Option<String>,
    /// Bare filename inside `audio/`, when this idea kept its recording.
    pub audio_filename: Option<String>,
    pub collection_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupLibrary {
    #[serde(default)]
    pub collections: Vec<BackupCollection>,
    #[serde(default)]
    pub ideas: Vec<BackupIdea>,
}

/// What a restore did, in the terms AC-AAT-data-04 asks to be reported.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutcome {
    pub ideas_added: usize,
    /// Same id, same content: already here, nothing to do.
    pub ideas_identical: usize,
    /// Same id, different content. Never overwritten; named so the user can
    /// look at them.
    pub conflicts: Vec<String>,
    pub collections_added: usize,
    pub audio_restored: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOutcome {
    /// Absolute path of the written package, for the user to find it.
    pub path: String,
    pub counts: BackupCounts,
    pub bytes: u64,
}

fn read_failure(context: &'static str) -> AppError {
    tracing::error!(target: "backup", context, "backup operation failed");
    AppError::new(ErrorCode::StorageWriteFailed)
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

async fn collect_library(pool: &SqlitePool) -> AppResult<BackupLibrary> {
    let collection_rows = sqlx::query("SELECT id, name, status, created_at FROM collections")
        .fetch_all(pool)
        .await?;
    let mut collections = Vec::with_capacity(collection_rows.len());
    for row in collection_rows {
        let status: String = row.try_get("status")?;
        collections.push(BackupCollection {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            status: CollectionStatus::from_wire(&status)?,
            created_at: row.try_get("created_at")?,
        });
    }

    let mut tags_by_idea: HashMap<String, Vec<String>> = HashMap::new();
    for row in sqlx::query(
        "SELECT it.idea_id AS idea_id, t.name AS name
         FROM idea_tags it JOIN tags t ON t.id = it.tag_id
         ORDER BY t.name",
    )
    .fetch_all(pool)
    .await?
    {
        let idea_id: String = row.try_get("idea_id")?;
        let name: String = row.try_get("name")?;
        tags_by_idea.entry(idea_id).or_default().push(name);
    }

    let mut collection_by_idea: HashMap<String, String> = HashMap::new();
    for row in sqlx::query("SELECT idea_id, collection_id FROM idea_collections")
        .fetch_all(pool)
        .await?
    {
        let idea_id: String = row.try_get("idea_id")?;
        collection_by_idea.insert(idea_id, row.try_get("collection_id")?);
    }

    // Every row in `ideas` travels: archived and trashed included, because both
    // are recoverable states and a backup that silently dropped the trash would
    // turn a restore into a deletion.
    let idea_rows = sqlx::query(
        "SELECT id, title, final_text, source_text, origin, status, created_at, updated_at,
                audio_filename, duration_ms, generated_by, generated_at
         FROM ideas ORDER BY created_at",
    )
    .fetch_all(pool)
    .await?;

    let mut ideas = Vec::with_capacity(idea_rows.len());
    for row in idea_rows {
        let id: String = row.try_get("id")?;
        let origin: String = row.try_get("origin")?;
        let status: String = row.try_get("status")?;
        ideas.push(BackupIdea {
            title: row.try_get("title")?,
            final_text: row.try_get("final_text")?,
            source_text: row.try_get("source_text")?,
            origin: IdeaOrigin::from_wire(&origin)?,
            status: IdeaStatus::from_wire(&status)?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            duration_ms: row.try_get("duration_ms")?,
            generated_by: row.try_get("generated_by")?,
            generated_at: row.try_get("generated_at")?,
            audio_filename: row.try_get("audio_filename")?,
            collection_id: collection_by_idea.remove(&id),
            tags: tags_by_idea.remove(&id).unwrap_or_default(),
            id,
        });
    }

    Ok(BackupLibrary { collections, ideas })
}

/// Writes the package. The file is built under a staging name and renamed at the
/// end, so an interrupted export never leaves something that looks complete.
pub async fn export(pool: &SqlitePool, root: &StorageRoot) -> AppResult<ExportOutcome> {
    let library = collect_library(pool).await?;
    let kept_dir = root.kept_audio_dir();

    let target = root.exports_dir().join(format!(
        "audiotext-{}.zip",
        Utc::now().format("%Y%m%d-%H%M%S")
    ));
    std::fs::create_dir_all(root.exports_dir())?;

    let staging = target.with_extension("zip.part");
    let mut audio_written = 0usize;

    {
        let file = std::fs::File::create(&staging)?;
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        let encoded = serde_json::to_vec_pretty(&library)
            .map_err(|_| read_failure("library could not be encoded"))?;
        writer
            .start_file(LIBRARY_ENTRY, options)
            .map_err(|_| read_failure("library entry could not be created"))?;
        std::io::Write::write_all(&mut writer, &encoded)?;

        for idea in &library.ideas {
            let Some(filename) = idea.audio_filename.as_deref() else {
                continue;
            };
            let Ok(path) = audio::safe_kept_path(&kept_dir, filename) else {
                continue;
            };
            // A missing file is not a reason to fail the whole export: the row
            // still travels, and the restore will simply have no audio for it.
            let Ok(bytes) = std::fs::read(&path) else {
                tracing::warn!(target: "backup", "a kept audio file was missing at export time");
                continue;
            };
            writer
                .start_file(format!("{AUDIO_PREFIX}{filename}"), options)
                .map_err(|_| read_failure("audio entry could not be created"))?;
            std::io::Write::write_all(&mut writer, &bytes)?;
            audio_written += 1;
        }

        let manifest = BackupManifest {
            format: FORMAT.to_string(),
            version: FORMAT_VERSION,
            exported_at: Utc::now().to_rfc3339(),
            counts: BackupCounts {
                ideas: library.ideas.len(),
                collections: library.collections.len(),
                audio: audio_written,
            },
        };
        let encoded = serde_json::to_vec_pretty(&manifest)
            .map_err(|_| read_failure("manifest could not be encoded"))?;
        writer
            .start_file(MANIFEST_ENTRY, options)
            .map_err(|_| read_failure("manifest entry could not be created"))?;
        std::io::Write::write_all(&mut writer, &encoded)?;

        let mut file = writer
            .finish()
            .map_err(|_| read_failure("package could not be finished"))?;
        std::io::Write::flush(&mut file)?;
        file.sync_all()?;
    }

    std::fs::rename(&staging, &target)?;
    let bytes = std::fs::metadata(&target)?.len();

    Ok(ExportOutcome {
        path: target.to_string_lossy().to_string(),
        counts: BackupCounts {
            ideas: library.ideas.len(),
            collections: library.collections.len(),
            audio: audio_written,
        },
        bytes,
    })
}

// ---------------------------------------------------------------------------
// Restore
// ---------------------------------------------------------------------------

fn rejected(message: &'static str) -> AppError {
    AppError::with_message(ErrorCode::InvalidInput, message)
}

/// The three shapes an entry name may take. Anything else — an absolute path, a
/// parent segment, a nested directory, an unexpected file — makes the whole
/// package invalid rather than being skipped, because a package containing
/// something we do not understand is not a package we should be applying.
fn classify_entry(name: &str) -> AppResult<EntryKind> {
    if name == MANIFEST_ENTRY {
        return Ok(EntryKind::Manifest);
    }
    if name == LIBRARY_ENTRY {
        return Ok(EntryKind::Library);
    }
    if let Some(filename) = name.strip_prefix(AUDIO_PREFIX) {
        let plain = !filename.is_empty()
            && !filename.contains('/')
            && !filename.contains('\\')
            && !filename.contains(':')
            && !filename.starts_with('.')
            && filename.ends_with(".wav");
        if plain {
            return Ok(EntryKind::Audio(filename.to_string()));
        }
    }
    Err(rejected(
        "O pacote contém um arquivo que não faz parte do formato de backup. Nada foi restaurado.",
    ))
}

enum EntryKind {
    Manifest,
    Library,
    Audio(String),
}

/// Reads one entry with a hard ceiling.
///
/// The declared size is checked first because it is free, and then the read is
/// bounded anyway: the header is part of the package, so a hostile one can
/// declare a kilobyte and deliver a gigabyte.
fn read_entry_bounded(entry: &mut impl Read, declared: u64, limit: u64) -> AppResult<Vec<u8>> {
    if declared > limit {
        return Err(rejected(
            "Um arquivo dentro do pacote passa do tamanho permitido. Nada foi restaurado.",
        ));
    }
    let mut buffer = Vec::with_capacity(declared.min(1024 * 1024) as usize);
    let read = entry
        .take(limit + 1)
        .read_to_end(&mut buffer)
        .map_err(|_| rejected("O pacote não pôde ser lido. Nada foi restaurado."))?;
    if read as u64 > limit {
        return Err(rejected(
            "Um arquivo dentro do pacote passa do tamanho permitido. Nada foi restaurado.",
        ));
    }
    Ok(buffer)
}

fn accept_len(value: &str, max: usize, message: &'static str) -> AppResult<()> {
    if value.chars().count() > max {
        return Err(rejected(message));
    }
    Ok(())
}

/// Everything about one package that must hold before a single row is written.
fn validate_library(library: &BackupLibrary) -> AppResult<()> {
    if library.ideas.len() > MAX_IDEAS {
        return Err(rejected(
            "O pacote declara mais ideias do que o limite suportado. Nada foi restaurado.",
        ));
    }

    for collection in &library.collections {
        if collection.id.trim().is_empty() || collection.name.trim().is_empty() {
            return Err(rejected("O pacote tem uma coleção sem id ou sem nome."));
        }
        accept_len(
            &collection.name,
            COLLECTION_NAME_MAX,
            "O pacote tem um nome de coleção acima do limite.",
        )?;
    }

    for idea in &library.ideas {
        if idea.id.trim().is_empty() {
            return Err(rejected("O pacote tem uma ideia sem id."));
        }
        if idea.title.trim().is_empty() || idea.final_text.trim().is_empty() {
            return Err(rejected(
                "O pacote tem uma ideia sem título ou sem texto. Nada foi restaurado.",
            ));
        }
        accept_len(
            &idea.title,
            TITLE_MAX_CHARS,
            "O pacote tem um título acima do limite.",
        )?;
        accept_len(
            &idea.final_text,
            TEXT_MAX_CHARS,
            "O pacote tem um texto acima do limite.",
        )?;
        if let Some(source) = idea.source_text.as_deref() {
            accept_len(
                source,
                TEXT_MAX_CHARS,
                "O pacote tem uma fonte acima do limite.",
            )?;
        }
        if idea.tags.len() > MAX_TAGS_PER_IDEA {
            return Err(rejected("O pacote tem uma ideia com tags demais."));
        }
        for tag in &idea.tags {
            accept_len(tag, TAG_NAME_MAX, "O pacote tem uma tag acima do limite.")?;
        }
        // The audio name is re-checked against the same policy the managed
        // directory uses, before it can name a file to write.
        if let Some(filename) = idea.audio_filename.as_deref() {
            if classify_entry(&format!("{AUDIO_PREFIX}{filename}")).is_err() {
                return Err(rejected(
                    "O pacote referencia um arquivo de áudio com nome inválido.",
                ));
            }
        }
    }
    Ok(())
}

struct PackageContents {
    library: BackupLibrary,
    audio: HashMap<String, Vec<u8>>,
}

/// Opens and fully validates a package without touching the library.
fn read_package(path: &Path) -> AppResult<PackageContents> {
    let file = std::fs::File::open(path).map_err(|error| {
        tracing::warn!(target: "backup", kind = ?error.kind(), "package could not be opened");
        AppError::with_message(
            ErrorCode::NotFound,
            "O pacote informado não foi encontrado ou não pôde ser aberto.",
        )
    })?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| {
        rejected("O arquivo informado não é um pacote válido. Nada foi restaurado.")
    })?;

    if archive.len() > MAX_ENTRIES {
        return Err(rejected(
            "O pacote tem arquivos demais. Nada foi restaurado.",
        ));
    }

    let mut manifest: Option<BackupManifest> = None;
    let mut library: Option<BackupLibrary> = None;
    let mut audio: HashMap<String, Vec<u8>> = HashMap::new();
    let mut total: u64 = 0;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| rejected("O pacote está corrompido. Nada foi restaurado."))?;

        if !entry.is_file() {
            // A directory entry carries no bytes; the names we accept have no
            // directories of their own beyond `audio/`.
            continue;
        }
        // `enclosed_name` is the crate's own traversal check; the classifier
        // below is ours. Both run: they refuse different things.
        if entry.enclosed_name().is_none() {
            return Err(rejected(
                "O pacote tenta escrever fora da pasta de restauração. Nada foi restaurado.",
            ));
        }

        let name = entry.name().to_string();
        let kind = classify_entry(&name)?;
        // Read before the mutable borrow below: the declared size is a field of
        // the same entry the reader consumes.
        let declared = entry.size();
        total = total.saturating_add(declared);
        if total > MAX_TOTAL_BYTES {
            return Err(rejected(
                "O pacote passa do tamanho total permitido. Nada foi restaurado.",
            ));
        }

        match kind {
            EntryKind::Manifest => {
                let bytes = read_entry_bounded(&mut entry, declared, MAX_MANIFEST_BYTES)?;
                manifest = Some(serde_json::from_slice(&bytes).map_err(|_| {
                    rejected("O manifesto do pacote não pôde ser lido. Nada foi restaurado.")
                })?);
            }
            EntryKind::Library => {
                let bytes = read_entry_bounded(&mut entry, declared, MAX_LIBRARY_BYTES)?;
                library = Some(serde_json::from_slice(&bytes).map_err(|_| {
                    rejected("O conteúdo do pacote não pôde ser lido. Nada foi restaurado.")
                })?);
            }
            EntryKind::Audio(filename) => {
                let bytes = read_entry_bounded(&mut entry, declared, audio::KEPT_AUDIO_MAX_BYTES)?;
                audio.insert(filename, bytes);
            }
        }
    }

    let manifest = manifest.ok_or_else(|| {
        rejected("O pacote não tem manifesto e não pode ser identificado. Nada foi restaurado.")
    })?;
    if manifest.format != FORMAT {
        return Err(rejected(
            "Este pacote não foi gerado pelo AudioText. Nada foi restaurado.",
        ));
    }
    if manifest.version > FORMAT_VERSION {
        return Err(rejected(
            "Este pacote foi gerado por uma versão mais nova do AudioText. Atualize o aplicativo antes de restaurar.",
        ));
    }

    let library = library
        .ok_or_else(|| rejected("O pacote não contém a biblioteca. Nada foi restaurado."))?;
    validate_library(&library)?;

    Ok(PackageContents { library, audio })
}

async fn existing_idea(pool: &SqlitePool, id: &str) -> AppResult<Option<BackupIdea>> {
    let Some(row) = sqlx::query(
        "SELECT id, title, final_text, source_text, origin, status, created_at, updated_at,
                audio_filename, duration_ms, generated_by, generated_at
         FROM ideas WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };

    let origin: String = row.try_get("origin")?;
    let status: String = row.try_get("status")?;
    Ok(Some(BackupIdea {
        id: row.try_get("id")?,
        title: row.try_get("title")?,
        final_text: row.try_get("final_text")?,
        source_text: row.try_get("source_text")?,
        origin: IdeaOrigin::from_wire(&origin)?,
        status: IdeaStatus::from_wire(&status)?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        duration_ms: row.try_get("duration_ms")?,
        generated_by: row.try_get("generated_by")?,
        generated_at: row.try_get("generated_at")?,
        audio_filename: row.try_get("audio_filename")?,
        collection_id: None,
        tags: Vec::new(),
    }))
}

/// Whether the row already here is the same idea the package carries.
///
/// `updated_at`, the collection and the tags are deliberately not compared: they
/// are the parts a user legitimately changes after a backup, and treating a
/// re-tagged idea as a conflict would make every second restore a wall of
/// warnings about items nothing is wrong with.
fn same_idea(existing: &BackupIdea, incoming: &BackupIdea) -> bool {
    existing.title == incoming.title
        && existing.final_text == incoming.final_text
        && existing.source_text == incoming.source_text
        && existing.origin == incoming.origin
        && existing.created_at == incoming.created_at
}

/// Applies a package to the library (AC-AAT-data-04).
pub async fn restore(
    pool: &SqlitePool,
    root: &StorageRoot,
    package: &Path,
) -> AppResult<RestoreOutcome> {
    let contents = read_package(package)?;
    let kept_dir = root.kept_audio_dir();
    std::fs::create_dir_all(&kept_dir)?;

    let mut outcome = RestoreOutcome::default();

    // Which ideas are actually new decides everything else: an idea already here
    // keeps its own audio, its own tags and its own collection.
    let mut incoming: Vec<&BackupIdea> = Vec::new();
    for idea in &contents.library.ideas {
        match existing_idea(pool, &idea.id).await? {
            None => incoming.push(idea),
            Some(existing) if same_idea(&existing, idea) => outcome.ideas_identical += 1,
            Some(_) => outcome.conflicts.push(idea.id.clone()),
        }
    }

    // Audio is written before the transaction and rolled back with it, so a
    // failed commit cannot leave a `.wav` for an idea that was never inserted.
    let mut staged = StagedFiles::new();
    for idea in &incoming {
        let Some(filename) = idea.audio_filename.as_deref() else {
            continue;
        };
        let Some(bytes) = contents.audio.get(filename) else {
            continue;
        };
        let target = audio::safe_kept_path(&kept_dir, filename)?;
        if target.exists() {
            // Never overwrite bytes that are already here.
            continue;
        }
        staged.write(&target, bytes)?;
    }
    outcome.audio_restored = staged.len();

    let mut transaction = pool.begin().await?;

    // A collection the user already has under the same name is the same
    // collection: reusing it keeps the unique index intact and avoids inventing
    // "Produto (2)".
    let mut collection_map: HashMap<String, String> = HashMap::new();
    for collection in &contents.library.collections {
        let by_id = sqlx::query("SELECT id FROM collections WHERE id = ?1")
            .bind(collection.id.as_str())
            .fetch_optional(&mut *transaction)
            .await?;
        if by_id.is_some() {
            collection_map.insert(collection.id.clone(), collection.id.clone());
            continue;
        }

        let by_name = sqlx::query("SELECT id FROM collections WHERE name = ?1 COLLATE NOCASE")
            .bind(collection.name.as_str())
            .fetch_optional(&mut *transaction)
            .await?;
        if let Some(row) = by_name {
            let existing_id: String = row.try_get("id")?;
            collection_map.insert(collection.id.clone(), existing_id);
            continue;
        }

        sqlx::query(
            "INSERT INTO collections (id, name, color, status, created_at)
             VALUES (?1, ?2, NULL, ?3, ?4)",
        )
        .bind(collection.id.as_str())
        .bind(collection.name.as_str())
        .bind(collection.status.as_str())
        .bind(collection.created_at.as_str())
        .execute(&mut *transaction)
        .await?;
        collection_map.insert(collection.id.clone(), collection.id.clone());
        outcome.collections_added += 1;
    }

    for idea in &incoming {
        let audio_filename = idea
            .audio_filename
            .as_deref()
            .filter(|filename| contents.audio.contains_key(*filename));

        sqlx::query(
            "INSERT INTO ideas
                (id, title, final_text, source_text, origin, status, created_at, updated_at,
                 audio_filename, duration_ms, generated_by, generated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        )
        .bind(idea.id.as_str())
        .bind(idea.title.as_str())
        .bind(idea.final_text.as_str())
        .bind(idea.source_text.as_deref())
        .bind(idea.origin.as_str())
        .bind(idea.status.as_str())
        .bind(idea.created_at.as_str())
        .bind(idea.updated_at.as_str())
        .bind(audio_filename)
        .bind(idea.duration_ms)
        .bind(idea.generated_by.as_deref())
        .bind(idea.generated_at.as_deref())
        .execute(&mut *transaction)
        .await?;

        if let Some(mapped) = idea
            .collection_id
            .as_deref()
            .and_then(|id| collection_map.get(id))
        {
            sqlx::query("INSERT INTO idea_collections (idea_id, collection_id) VALUES (?1, ?2)")
                .bind(idea.id.as_str())
                .bind(mapped.as_str())
                .execute(&mut *transaction)
                .await?;
        }

        for tag in &idea.tags {
            let existing = sqlx::query("SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE")
                .bind(tag.as_str())
                .fetch_optional(&mut *transaction)
                .await?;
            let tag_id: String = match existing {
                Some(row) => row.try_get("id")?,
                None => {
                    let id = Uuid::new_v4().to_string();
                    sqlx::query("INSERT INTO tags (id, name) VALUES (?1, ?2)")
                        .bind(id.as_str())
                        .bind(tag.as_str())
                        .execute(&mut *transaction)
                        .await?;
                    id
                }
            };
            sqlx::query("INSERT OR IGNORE INTO idea_tags (idea_id, tag_id) VALUES (?1, ?2)")
                .bind(idea.id.as_str())
                .bind(tag_id.as_str())
                .execute(&mut *transaction)
                .await?;
        }

        outcome.ideas_added += 1;
    }

    transaction.commit().await?;
    staged.commit();

    Ok(outcome)
}

/// Writes a package built in memory. Only the tests use it, to produce hostile
/// packages without going through `export`.
pub fn write_package(target: &Path, entries: &[(String, Vec<u8>)]) -> AppResult<()> {
    let mut buffer = Vec::new();
    {
        let cursor = std::io::Cursor::new(&mut buffer);
        let mut writer = zip::ZipWriter::new(cursor);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in entries {
            writer
                .start_file(name.as_str(), options)
                .map_err(|_| read_failure("entry could not be created"))?;
            std::io::Write::write_all(&mut writer, bytes)?;
        }
        writer
            .finish()
            .map_err(|_| read_failure("package could not be finished"))?;
    }
    write_atomic(target, &buffer)
}

/// A manifest for a package built by hand in the tests.
pub fn manifest_bytes(counts: BackupCounts) -> Vec<u8> {
    serde_json::to_vec(&BackupManifest {
        format: FORMAT.to_string(),
        version: FORMAT_VERSION,
        exported_at: Utc::now().to_rfc3339(),
        counts,
    })
    .unwrap_or_default()
}

/// Where a package written by this app lands, so the window can name it.
pub fn exports_dir(root: &StorageRoot) -> PathBuf {
    root.exports_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_three_declared_entry_shapes_are_accepted() {
        assert!(matches!(
            classify_entry("manifest.json"),
            Ok(EntryKind::Manifest)
        ));
        assert!(matches!(
            classify_entry("library.json"),
            Ok(EntryKind::Library)
        ));
        assert!(matches!(
            classify_entry("audio/a.wav"),
            Ok(EntryKind::Audio(_))
        ));
    }

    /// Traversal, absolute paths, nested directories and unexpected files. Each
    /// one invalidates the package rather than being skipped.
    #[test]
    fn a_hostile_entry_name_invalidates_the_package() {
        for hostile in [
            "../fora.wav",
            "audio/../../fora.wav",
            "audio/sub/dir.wav",
            "audio/..\\fora.wav",
            "C:/Windows/System32/evil.wav",
            "/etc/passwd",
            "settings.json",
            "audio/",
            "audio/.oculto.wav",
            "audio/programa.exe",
        ] {
            assert!(
                classify_entry(hostile).is_err(),
                "aceitou a entrada {hostile:?}"
            );
        }
    }

    /// The declared size is a claim, not a fact: the read is bounded anyway.
    #[test]
    fn an_entry_that_lies_about_its_size_is_cut_off() {
        let payload = vec![b'a'; 1024];
        let error = read_entry_bounded(&mut payload.as_slice(), 10, 100).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(
            error.message.contains("Nada foi restaurado"),
            "{}",
            error.message
        );
    }

    #[test]
    fn an_entry_within_the_limit_is_read_whole() {
        let payload = b"conteudo".to_vec();
        assert_eq!(
            read_entry_bounded(&mut payload.as_slice(), 8, 1024).unwrap(),
            payload
        );
    }

    fn idea(id: &str) -> BackupIdea {
        BackupIdea {
            id: id.to_string(),
            title: "Título".into(),
            final_text: "texto".into(),
            source_text: None,
            origin: IdeaOrigin::Manual,
            status: IdeaStatus::Active,
            created_at: "2026-08-13T12:00:00+00:00".into(),
            updated_at: "2026-08-13T12:00:00+00:00".into(),
            duration_ms: None,
            generated_by: None,
            generated_at: None,
            audio_filename: None,
            collection_id: None,
            tags: Vec::new(),
        }
    }

    #[test]
    fn a_library_above_the_declared_limits_is_refused_before_any_write() {
        let long_title = BackupIdea {
            title: "t".repeat(TITLE_MAX_CHARS + 1),
            ..idea("a")
        };
        assert!(validate_library(&BackupLibrary {
            ideas: vec![long_title],
            ..BackupLibrary::default()
        })
        .is_err());

        let too_many_tags = BackupIdea {
            tags: (0..=MAX_TAGS_PER_IDEA)
                .map(|index| format!("t{index}"))
                .collect(),
            ..idea("b")
        };
        assert!(validate_library(&BackupLibrary {
            ideas: vec![too_many_tags],
            ..BackupLibrary::default()
        })
        .is_err());

        let empty_text = BackupIdea {
            final_text: "   ".into(),
            ..idea("c")
        };
        assert!(validate_library(&BackupLibrary {
            ideas: vec![empty_text],
            ..BackupLibrary::default()
        })
        .is_err());
    }

    /// An idea naming an audio file that could escape the managed directory is
    /// refused at validation, before the write loop can use the name.
    #[test]
    fn an_idea_naming_an_escaping_audio_file_is_refused() {
        let escaping = BackupIdea {
            audio_filename: Some("../../fora.wav".into()),
            ..idea("a")
        };
        assert!(validate_library(&BackupLibrary {
            ideas: vec![escaping],
            ..BackupLibrary::default()
        })
        .is_err());
    }

    #[test]
    fn a_valid_library_passes_validation() {
        validate_library(&BackupLibrary {
            collections: vec![BackupCollection {
                id: "col-1".into(),
                name: "Produto".into(),
                status: CollectionStatus::Active,
                created_at: "2026-08-13T12:00:00+00:00".into(),
            }],
            ideas: vec![idea("a")],
        })
        .unwrap();
    }

    /// What "identical" means, and what it deliberately ignores.
    #[test]
    fn identity_compares_content_not_the_parts_a_user_edits_afterwards() {
        let original = idea("a");

        let retagged = BackupIdea {
            tags: vec!["nova".into()],
            updated_at: "2026-09-01T12:00:00+00:00".into(),
            collection_id: Some("col-1".into()),
            ..idea("a")
        };
        assert!(same_idea(&original, &retagged));

        let rewritten = BackupIdea {
            final_text: "outro texto".into(),
            ..idea("a")
        };
        assert!(!same_idea(&original, &rewritten));
    }
}
