//! Idea repository.
//!
//! Two invariants drive this module:
//!
//! * `source_text` (raw transcript / clipboard snapshot) and `final_text` (what
//!   the user edited) are separate columns and never overwrite each other.
//! * Persisting a capture is atomic across the database row, the idempotency
//!   ledger and the kept audio file. A crash leaves either the previous state
//!   or a complete idea, never a half-written one.

use crate::error::{AppError, AppResult, ErrorCode};
use crate::storage::audio;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::path::Path;
use uuid::Uuid;

pub const TITLE_MAX_CHARS: usize = 200;
pub const TEXT_MAX_CHARS: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdeaOrigin {
    Voice,
    Clipboard,
    Manual,
}

impl IdeaOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::Clipboard => "clipboard",
            Self::Manual => "manual",
        }
    }

    pub fn from_wire(value: &str) -> AppResult<Self> {
        match value {
            "voice" => Ok(Self::Voice),
            "clipboard" => Ok(Self::Clipboard),
            "manual" => Ok(Self::Manual),
            _ => Err(AppError::new(ErrorCode::StorageReadFailed)),
        }
    }

    /// pt-BR label used by the deterministic title fallback.
    fn fallback_label(self) -> &'static str {
        match self {
            Self::Voice => "Ideia falada",
            Self::Clipboard => "Texto do clipboard",
            Self::Manual => "Texto",
        }
    }
}

/// Where an idea sits in its lifecycle (AC-AAT-library-03).
///
/// `archived` is out of focus but intact; `trashed` is recoverable and is the
/// only place permanent deletion can be reached from. Nothing here is ever a
/// row that got quietly removed: the three states are the whole of what "gone"
/// can mean in this app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdeaStatus {
    Active,
    Archived,
    Trashed,
}

impl IdeaStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Archived => "archived",
            Self::Trashed => "trashed",
        }
    }

    pub fn from_wire(value: &str) -> AppResult<Self> {
        match value {
            "active" => Ok(Self::Active),
            "archived" => Ok(Self::Archived),
            "trashed" => Ok(Self::Trashed),
            _ => Err(AppError::new(ErrorCode::StorageReadFailed)),
        }
    }
}

/// The collection an idea belongs to, as the window renders it.
///
/// `archived` travels with the name rather than being folded into it: archiving
/// a collection must not archive or hide its ideas, so the association stays
/// listed and stays labelled as archived until the user restores the collection
/// or moves the idea elsewhere (AC-AAT-organize-02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionRef {
    pub id: String,
    pub name: String,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaSummary {
    pub id: String,
    pub title: String,
    pub snippet: String,
    pub origin: IdeaOrigin,
    pub status: IdeaStatus,
    pub created_at: String,
    pub updated_at: String,
    pub tags: Vec<String>,
    pub collection: Option<CollectionRef>,
    pub audio_kept: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeaDetail {
    pub id: String,
    pub title: String,
    pub final_text: String,
    pub source_text: Option<String>,
    pub origin: IdeaOrigin,
    pub status: IdeaStatus,
    pub created_at: String,
    pub updated_at: String,
    pub tags: Vec<String>,
    pub collection: Option<CollectionRef>,
    pub audio_kept: bool,
    pub duration_ms: Option<i64>,
    /// Provider and model that produced `final_text`, when it was generated
    /// rather than spoken or typed. `None` is the normal case.
    pub generated_by: Option<String>,
    pub generated_at: Option<String>,
}

/// Everything needed to persist one capture, resolved before the transaction
/// opens so the critical section stays short.
pub struct NewCapture<'a> {
    pub final_text: &'a str,
    pub raw_transcript: &'a str,
    pub duration_ms: i64,
    /// Temporary WAV to promote when the user chose Keep.
    pub temp_audio: Option<&'a Path>,
    pub keep_audio: bool,
    pub operation_id: &'a str,
    pub kept_audio_dir: &'a Path,
}

#[derive(Debug)]
pub struct PersistOutcome {
    pub idea_id: String,
    /// False when `operation_id` had already been persisted by an earlier click.
    pub created: bool,
}

/// First non-empty line, trimmed and capped. Falls back to origin + timestamp
/// when the text carries nothing usable (AC-AAT-library-01).
pub fn derive_title(text: &str, origin: IdeaOrigin, created_at: DateTime<Utc>) -> String {
    let candidate = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();

    if candidate.is_empty() {
        let local = created_at.with_timezone(&chrono::Local);
        return format!(
            "{} · {}",
            origin.fallback_label(),
            local.format("%d/%m/%Y %H:%M")
        );
    }

    // Cap by characters, not bytes: a hard byte slice would split a multi-byte
    // grapheme and produce invalid UTF-8.
    if candidate.chars().count() <= TITLE_MAX_CHARS {
        return candidate.to_string();
    }
    candidate
        .chars()
        .take(TITLE_MAX_CHARS - 1)
        .collect::<String>()
        + "…"
}

// Listing lives in `storage::search`, which owns every filtered read of the
// library. The two names below stay reachable from here because the three
// surfaces, the quick flows and the integration tests all learned to ask this
// module for a list, and a filtered read is still a read of the same rows.
pub use super::search::{list_ideas, list_ideas_in};

pub async fn get_idea(pool: &SqlitePool, id: &str) -> AppResult<IdeaDetail> {
    let row = sqlx::query(
        "SELECT id, title, final_text, source_text, origin, status, created_at, updated_at, audio_filename, duration_ms, generated_by, generated_at
         FROM ideas WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;

    let origin: String = row.try_get("origin")?;
    let status: String = row.try_get("status")?;
    let audio_filename: Option<String> = row.try_get("audio_filename")?;

    Ok(IdeaDetail {
        id: row.try_get("id")?,
        title: row.try_get("title")?,
        final_text: row.try_get("final_text")?,
        source_text: row.try_get("source_text")?,
        origin: IdeaOrigin::from_wire(&origin)?,
        status: IdeaStatus::from_wire(&status)?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        tags: load_tags(pool, id).await?,
        collection: load_collection(pool, id).await?,
        audio_kept: audio_filename.is_some(),
        duration_ms: row.try_get("duration_ms")?,
        generated_by: row.try_get("generated_by")?,
        generated_at: row.try_get("generated_at")?,
    })
}

async fn load_tags(pool: &SqlitePool, idea_id: &str) -> AppResult<Vec<String>> {
    let rows = sqlx::query(
        "SELECT t.name FROM tags t
         JOIN idea_tags it ON it.tag_id = t.id
         WHERE it.idea_id = ?1
         ORDER BY t.name",
    )
    .bind(idea_id)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| Ok(row.try_get("name")?))
        .collect()
}

async fn load_collection(pool: &SqlitePool, idea_id: &str) -> AppResult<Option<CollectionRef>> {
    let row = sqlx::query(
        "SELECT c.id, c.name, c.status FROM collections c
         JOIN idea_collections ic ON ic.collection_id = c.id
         WHERE ic.idea_id = ?1
         LIMIT 1",
    )
    .bind(idea_id)
    .fetch_optional(pool)
    .await?;
    match row {
        Some(row) => {
            let status: String = row.try_get("status")?;
            Ok(Some(CollectionRef {
                id: row.try_get("id")?,
                name: row.try_get("name")?,
                archived: status == "archived",
            }))
        }
        None => Ok(None),
    }
}

/// Persists one capture idempotently.
///
/// Ordering matters: the kept audio is staged and promoted *before* the commit,
/// and rolled back if the commit fails. The alternative — commit then copy —
/// can produce a row whose `audio_filename` points at nothing.
pub async fn persist_capture(
    pool: &SqlitePool,
    capture: NewCapture<'_>,
) -> AppResult<PersistOutcome> {
    let final_text = capture.final_text.trim();
    if final_text.is_empty() || final_text.chars().count() > TEXT_MAX_CHARS {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "O texto final precisa ter entre 1 e 100.000 caracteres.",
        ));
    }
    validate_operation_id(capture.operation_id)?;

    // A repeated click resolves here without touching anything.
    if let Some(idea_id) = already_persisted(pool, capture.operation_id).await? {
        return Ok(PersistOutcome {
            idea_id,
            created: false,
        });
    }

    let now = Utc::now();
    let idea_id = Uuid::new_v4().to_string();
    let title = derive_title(final_text, IdeaOrigin::Voice, now);

    let promoted = if capture.keep_audio {
        match capture.temp_audio {
            Some(source) if source.exists() => Some(audio::promote_audio(
                source,
                capture.kept_audio_dir,
                &idea_id,
            )?),
            // Keep was requested but the buffer is already gone. Save the text
            // rather than failing the whole idea, and report no audio.
            _ => None,
        }
    } else {
        None
    };

    let audio_filename = promoted.as_ref().and_then(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_string())
    });

    let transaction_result = async {
        let mut transaction = pool.begin().await?;

        sqlx::query(
            "INSERT INTO ideas
                (id, title, final_text, source_text, origin, status, created_at, updated_at, audio_filename, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6, ?6, ?7, ?8)",
        )
        .bind(idea_id.as_str())
        .bind(title.as_str())
        .bind(final_text)
        .bind(capture.raw_transcript)
        .bind(IdeaOrigin::Voice.as_str())
        .bind(now.to_rfc3339())
        .bind(audio_filename.as_deref())
        .bind(capture.duration_ms)
        .execute(&mut *transaction)
        .await?;

        sqlx::query(
            "INSERT INTO persist_operations (operation_id, idea_id, created_at)
             VALUES (?1, ?2, ?3)",
        )
        .bind(capture.operation_id)
        .bind(idea_id.as_str())
        .bind(now.to_rfc3339())
        .execute(&mut *transaction)
        .await?;

        transaction.commit().await?;
        Ok::<(), AppError>(())
    }
    .await;

    if let Err(error) = transaction_result {
        // Undo the promotion so no orphan audio survives a failed save.
        if let Some(path) = promoted {
            let _ = std::fs::remove_file(path);
        }
        // A unique-constraint collision means a concurrent click won the race.
        if let Some(idea_id) = already_persisted(pool, capture.operation_id).await? {
            return Ok(PersistOutcome {
                idea_id,
                created: false,
            });
        }
        return Err(error);
    }

    Ok(PersistOutcome {
        idea_id,
        created: true,
    })
}

/// Everything needed to persist one explanation.
///
/// The source and the derived text arrive together and are written in the same
/// row: that pairing *is* the provenance relationship AC-AAT-explain-04 asks
/// for, and it means a later edit to the explanation can never overwrite what
/// was actually copied.
pub struct NewExplanation<'a> {
    pub explanation: &'a str,
    pub source_text: &'a str,
    /// Provider and model, in words. Never a URL, never a key.
    pub generated_by: &'a str,
    pub operation_id: &'a str,
}

/// Looks up an operation that has already been persisted.
///
/// Shared by both persist paths so a repeated click resolves the same way for
/// an explanation as it does for a capture (AC-AAT-experience-07).
async fn already_persisted(pool: &SqlitePool, operation_id: &str) -> AppResult<Option<String>> {
    let row = sqlx::query("SELECT idea_id FROM persist_operations WHERE operation_id = ?1")
        .bind(operation_id)
        .fetch_optional(pool)
        .await?;
    match row {
        Some(row) => Ok(Some(row.try_get("idea_id")?)),
        None => Ok(None),
    }
}

fn validate_operation_id(operation_id: &str) -> AppResult<()> {
    if operation_id.is_empty() || operation_id.len() > 64 {
        return Err(AppError::new(ErrorCode::InvalidInput));
    }
    Ok(())
}

/// Persists one explanation idempotently.
///
/// There is no partial write to guard against here the way `persist_capture`
/// guards the audio copy: the row and the ledger entry go in one transaction, so
/// a failure anywhere leaves the library exactly as it was and the explanation
/// still on screen (AC-AAT-explain-05).
pub async fn persist_explanation(
    pool: &SqlitePool,
    explanation: NewExplanation<'_>,
) -> AppResult<PersistOutcome> {
    let text = explanation.explanation.trim();
    if text.is_empty() || text.chars().count() > TEXT_MAX_CHARS {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "A explicação precisa ter entre 1 e 100.000 caracteres.",
        ));
    }
    let source = explanation.source_text.trim();
    if source.is_empty() {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "A fonte da explicação não pode estar vazia.",
        ));
    }
    validate_operation_id(explanation.operation_id)?;

    if let Some(idea_id) = already_persisted(pool, explanation.operation_id).await? {
        return Ok(PersistOutcome {
            idea_id,
            created: false,
        });
    }

    let now = Utc::now();
    let idea_id = Uuid::new_v4().to_string();
    let title = derive_title(text, IdeaOrigin::Clipboard, now);

    let transaction_result = async {
        let mut transaction = pool.begin().await?;

        sqlx::query(
            "INSERT INTO ideas
                (id, title, final_text, source_text, origin, status, created_at, updated_at, generated_by, generated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6, ?6, ?7, ?6)",
        )
        .bind(idea_id.as_str())
        .bind(title.as_str())
        .bind(text)
        .bind(source)
        .bind(IdeaOrigin::Clipboard.as_str())
        .bind(now.to_rfc3339())
        .bind(explanation.generated_by)
        .execute(&mut *transaction)
        .await?;

        sqlx::query(
            "INSERT INTO persist_operations (operation_id, idea_id, created_at)
             VALUES (?1, ?2, ?3)",
        )
        .bind(explanation.operation_id)
        .bind(idea_id.as_str())
        .bind(now.to_rfc3339())
        .execute(&mut *transaction)
        .await?;

        transaction.commit().await?;
        Ok::<(), AppError>(())
    }
    .await;

    if let Err(error) = transaction_result {
        // A unique-constraint collision means a concurrent click won the race.
        if let Some(idea_id) = already_persisted(pool, explanation.operation_id).await? {
            return Ok(PersistOutcome {
                idea_id,
                created: false,
            });
        }
        return Err(error);
    }

    Ok(PersistOutcome {
        idea_id,
        created: true,
    })
}

// ---------------------------------------------------------------------------
// CAP-AAT-library — manual entry, editing and lifecycle
// ---------------------------------------------------------------------------

/// Boundary validation for a title the user typed (AC-AAT-library-05).
///
/// The message names the limit rather than saying "inválido": a rejection the
/// user cannot act on is the same as no rejection at all.
fn accept_title(title: &str) -> AppResult<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "O título não pode ficar vazio.",
        ));
    }
    if trimmed.chars().count() > TITLE_MAX_CHARS {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "O título precisa ter no máximo 200 caracteres.",
        ));
    }
    Ok(trimmed.to_string())
}

fn accept_text(text: &str) -> AppResult<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > TEXT_MAX_CHARS {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "O texto precisa ter entre 1 e 100.000 caracteres.",
        ));
    }
    Ok(trimmed.to_string())
}

/// A typed idea. The third origin, and the only one with no source of its own:
/// nothing was transcribed and nothing was copied, so `source_text` stays null
/// instead of duplicating `final_text` to fill the column.
pub struct NewManualIdea<'a> {
    /// `None` falls back to the same derivation voice and clipboard use.
    pub title: Option<&'a str>,
    pub text: &'a str,
    pub operation_id: &'a str,
}

/// Creates a typed idea idempotently (AC-AAT-library-01).
///
/// It shares `persist_operations` with the two quick flows on purpose: three
/// entry points writing to one library must also share one answer to "did this
/// click already happen".
pub async fn create_manual_idea(
    pool: &SqlitePool,
    idea: NewManualIdea<'_>,
) -> AppResult<PersistOutcome> {
    let text = accept_text(idea.text)?;
    validate_operation_id(idea.operation_id)?;

    let now = Utc::now();
    let title = match idea.title {
        Some(given) if !given.trim().is_empty() => accept_title(given)?,
        _ => derive_title(&text, IdeaOrigin::Manual, now),
    };

    if let Some(idea_id) = already_persisted(pool, idea.operation_id).await? {
        return Ok(PersistOutcome {
            idea_id,
            created: false,
        });
    }

    let idea_id = Uuid::new_v4().to_string();
    let transaction_result = async {
        let mut transaction = pool.begin().await?;

        sqlx::query(
            "INSERT INTO ideas
                (id, title, final_text, source_text, origin, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, NULL, ?4, 'active', ?5, ?5)",
        )
        .bind(idea_id.as_str())
        .bind(title.as_str())
        .bind(text.as_str())
        .bind(IdeaOrigin::Manual.as_str())
        .bind(now.to_rfc3339())
        .execute(&mut *transaction)
        .await?;

        sqlx::query(
            "INSERT INTO persist_operations (operation_id, idea_id, created_at)
             VALUES (?1, ?2, ?3)",
        )
        .bind(idea.operation_id)
        .bind(idea_id.as_str())
        .bind(now.to_rfc3339())
        .execute(&mut *transaction)
        .await?;

        transaction.commit().await?;
        Ok::<(), AppError>(())
    }
    .await;

    if let Err(error) = transaction_result {
        if let Some(idea_id) = already_persisted(pool, idea.operation_id).await? {
            return Ok(PersistOutcome {
                idea_id,
                created: false,
            });
        }
        return Err(error);
    }

    Ok(PersistOutcome {
        idea_id,
        created: true,
    })
}

/// Edits title and final text (AC-AAT-library-02).
///
/// `source_text` is deliberately absent from the UPDATE. The raw transcript and
/// the clipboard snapshot are the record of what actually happened; an edit is
/// the user's account of it, and the two must never collapse into one column.
/// Validation runs before the statement, so a rejected edit writes nothing.
pub async fn update_idea(
    pool: &SqlitePool,
    id: &str,
    title: &str,
    final_text: &str,
) -> AppResult<()> {
    let title = accept_title(title)?;
    let text = accept_text(final_text)?;

    let affected = sqlx::query(
        "UPDATE ideas SET title = ?2, final_text = ?3, updated_at = ?4
         WHERE id = ?1",
    )
    .bind(id)
    .bind(title.as_str())
    .bind(text.as_str())
    .bind(Utc::now().to_rfc3339())
    .execute(pool)
    .await?
    .rows_affected();

    if affected == 0 {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    Ok(())
}

/// Whether a lifecycle move is offered at all.
///
/// Written as an explicit table rather than "any status to any status" because
/// two of the moves must not exist: nothing goes from the trash straight back
/// into the archive (the user restores it and archives it again if that is what
/// they meant), and permanent deletion is reachable only from the trash.
fn transition_allowed(from: IdeaStatus, to: IdeaStatus) -> bool {
    matches!(
        (from, to),
        (IdeaStatus::Active, IdeaStatus::Archived)
            | (IdeaStatus::Active, IdeaStatus::Trashed)
            | (IdeaStatus::Archived, IdeaStatus::Active)
            | (IdeaStatus::Archived, IdeaStatus::Trashed)
            | (IdeaStatus::Trashed, IdeaStatus::Active)
    )
}

async fn current_status(pool: &SqlitePool, id: &str) -> AppResult<(IdeaStatus, Option<String>)> {
    let row = sqlx::query("SELECT status, audio_filename FROM ideas WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;

    let status: String = row.try_get("status")?;
    Ok((
        IdeaStatus::from_wire(&status)?,
        row.try_get("audio_filename")?,
    ))
}

/// Moves an idea between active, archived and trashed (AC-AAT-library-03).
///
/// Nothing is deleted here and no relation is dropped: an archived idea keeps
/// its collection and tags, which is what makes the move recoverable and what
/// lets the archived association stay visible.
pub async fn set_status(pool: &SqlitePool, id: &str, next: IdeaStatus) -> AppResult<()> {
    let (current, _) = current_status(pool, id).await?;

    // Asking for the state it is already in is a repeated click, not an error:
    // the user wanted it archived and it is archived.
    if current == next {
        return Ok(());
    }
    if !transition_allowed(current, next) {
        return Err(AppError::with_message(
            ErrorCode::InvalidTransition,
            "Restaure a ideia antes de mover para outro estado.",
        ));
    }

    sqlx::query("UPDATE ideas SET status = ?2, updated_at = ?3 WHERE id = ?1")
        .bind(id)
        .bind(next.as_str())
        .bind(Utc::now().to_rfc3339())
        .execute(pool)
        .await?;
    Ok(())
}

/// Deletes an idea, its relations and its kept audio for good
/// (AC-AAT-library-03, AC-AAT-data-01).
///
/// The file goes first, and its removal is proven before the row is touched. If
/// the audio cannot be deleted — locked by a player, a permission problem — the
/// idea stays exactly as it was and the user is told, because the alternative is
/// reporting success over audio that is still sitting on the disk. The row
/// deletion then takes the relations with it through `ON DELETE CASCADE`.
pub async fn delete_permanently(pool: &SqlitePool, id: &str, kept_dir: &Path) -> AppResult<()> {
    let (status, audio_filename) = current_status(pool, id).await?;
    if status != IdeaStatus::Trashed {
        return Err(AppError::with_message(
            ErrorCode::InvalidTransition,
            "Mova a ideia para a lixeira antes de excluir definitivamente.",
        ));
    }

    if let Some(filename) = audio_filename {
        audio::remove_kept_file(&audio::safe_kept_path(kept_dir, &filename)?)?;
    }

    sqlx::query("DELETE FROM ideas WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Drops the audio the user had chosen to keep, without touching the text
/// (AC-AAT-data-01, AC-AAT-data-06).
///
/// The file goes first and its removal is proven before the column is cleared,
/// for the same reason permanent deletion does it in that order: the failure
/// this ordering can produce is a row that still claims an audio which is
/// already gone — cosmetic, and healed the next time playback is asked for. The
/// opposite ordering produces a row that says the audio is gone while the file
/// is still on the disk, which is a privacy claim the app would be breaking.
pub async fn remove_kept_audio(pool: &SqlitePool, id: &str, kept_dir: &Path) -> AppResult<()> {
    let (_, audio_filename) = current_status(pool, id).await?;
    let Some(filename) = audio_filename else {
        // Nothing kept: the end state the caller asked for already holds.
        return Ok(());
    };

    audio::remove_kept_file(&audio::safe_kept_path(kept_dir, &filename)?)?;
    clear_audio_filename(pool, id).await
}

/// The bare filename of the kept recording, when there is one.
///
/// Separate from `IdeaDetail`, which carries `audio_kept` as a boolean: the
/// window is told whether audio exists, never where it is.
pub async fn kept_audio_filename(pool: &SqlitePool, id: &str) -> AppResult<Option<String>> {
    let (_, filename) = current_status(pool, id).await?;
    Ok(filename)
}

/// Forgets the audio column. Used after a proven removal and when playback
/// finds the file already gone, so a row cannot go on claiming an audio that
/// does not exist.
pub async fn clear_audio_filename(pool: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE ideas SET audio_filename = NULL, updated_at = ?2 WHERE id = ?1")
        .bind(id)
        .bind(Utc::now().to_rfc3339())
        .execute(pool)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// CAP-AAT-organize — collections and tags
// ---------------------------------------------------------------------------

/// Matches the schema `CHECK`. Declared here too so the rejection reaches the
/// user as a sentence naming the limit instead of a constraint violation.
pub const COLLECTION_NAME_MAX: usize = 80;
pub const TAG_NAME_MAX: usize = 40;

/// V1 ceiling per idea. More than this is a taxonomy, and a taxonomy is the
/// board this product deliberately does not have (AC-AAT-organize-03).
pub const MAX_TAGS_PER_IDEA: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CollectionStatus {
    Active,
    Archived,
}

impl CollectionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Archived => "archived",
        }
    }

    pub fn from_wire(value: &str) -> AppResult<Self> {
        match value {
            "active" => Ok(Self::Active),
            "archived" => Ok(Self::Archived),
            _ => Err(AppError::new(ErrorCode::StorageReadFailed)),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionSummary {
    pub id: String,
    pub name: String,
    pub status: CollectionStatus,
    /// Ideas associated with it, in every lifecycle state. Archiving a
    /// collection does not change this number, which is the point.
    pub idea_count: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagSummary {
    pub name: String,
    pub idea_count: i64,
}

fn accept_collection_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "O nome da coleção não pode ficar vazio.",
        ));
    }
    if trimmed.chars().count() > COLLECTION_NAME_MAX {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "O nome da coleção precisa ter no máximo 80 caracteres.",
        ));
    }
    Ok(trimmed.to_string())
}

/// One tag, as it will be stored.
///
/// Internal whitespace is collapsed so `"nota  fiscal"` and `"nota fiscal"` are
/// the same tag rather than two that look identical in the list. Control
/// characters are dropped: they are invisible, so a tag carrying one could never
/// be matched by typing it.
fn normalise_tag(raw: &str) -> AppResult<String> {
    let cleaned = raw
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");

    if collapsed.is_empty() {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Uma tag não pode ficar vazia.",
        ));
    }
    if collapsed.chars().count() > TAG_NAME_MAX {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Cada tag precisa ter no máximo 40 caracteres.",
        ));
    }
    Ok(collapsed)
}

/// The whole set an idea will carry, normalised and deduplicated.
///
/// Deduplication is case-insensitive because the unique index is: without it,
/// asking for `Fiscal` and `fiscal` would resolve to the same row twice and the
/// second link would violate the primary key mid-transaction.
fn accept_tag_set(raw: &[String]) -> AppResult<Vec<String>> {
    let mut accepted: Vec<String> = Vec::with_capacity(raw.len());
    for candidate in raw {
        let tag = normalise_tag(candidate)?;
        if !accepted
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&tag))
        {
            accepted.push(tag);
        }
    }
    if accepted.len() > MAX_TAGS_PER_IDEA {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Uma ideia pode ter no máximo 12 tags.",
        ));
    }
    Ok(accepted)
}

pub async fn list_collections(pool: &SqlitePool) -> AppResult<Vec<CollectionSummary>> {
    let rows = sqlx::query(
        "SELECT c.id, c.name, c.status, c.created_at,
                (SELECT COUNT(*) FROM idea_collections ic WHERE ic.collection_id = c.id)
                    AS idea_count
         FROM collections c
         ORDER BY c.status ASC, c.name COLLATE NOCASE ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut collections = Vec::with_capacity(rows.len());
    for row in rows {
        let status: String = row.try_get("status")?;
        collections.push(CollectionSummary {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            status: CollectionStatus::from_wire(&status)?,
            idea_count: row.try_get("idea_count")?,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(collections)
}

/// Looks up a collection by name, ignoring case, optionally excluding one id.
///
/// The unique index is `NOCASE`, so a duplicate would otherwise surface as a
/// constraint violation — a storage failure the user cannot act on, for
/// something that is really "you already have one of those".
async fn collection_named(
    pool: &SqlitePool,
    name: &str,
    excluding: Option<&str>,
) -> AppResult<Option<String>> {
    let row = sqlx::query(
        "SELECT id FROM collections
         WHERE name = ?1 COLLATE NOCASE AND (?2 IS NULL OR id <> ?2)
         LIMIT 1",
    )
    .bind(name)
    .bind(excluding)
    .fetch_optional(pool)
    .await?;
    match row {
        Some(row) => Ok(Some(row.try_get("id")?)),
        None => Ok(None),
    }
}

async fn collection_summary(pool: &SqlitePool, id: &str) -> AppResult<CollectionSummary> {
    let row = sqlx::query(
        "SELECT c.id, c.name, c.status, c.created_at,
                (SELECT COUNT(*) FROM idea_collections ic WHERE ic.collection_id = c.id)
                    AS idea_count
         FROM collections c WHERE c.id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;

    let status: String = row.try_get("status")?;
    Ok(CollectionSummary {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        status: CollectionStatus::from_wire(&status)?,
        idea_count: row.try_get("idea_count")?,
        created_at: row.try_get("created_at")?,
    })
}

pub async fn create_collection(pool: &SqlitePool, name: &str) -> AppResult<CollectionSummary> {
    let name = accept_collection_name(name)?;
    if collection_named(pool, &name, None).await?.is_some() {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Já existe uma coleção com esse nome.",
        ));
    }

    let id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO collections (id, name, color, status, created_at)
         VALUES (?1, ?2, NULL, 'active', ?3)",
    )
    .bind(id.as_str())
    .bind(name.as_str())
    .bind(Utc::now().to_rfc3339())
    .execute(pool)
    .await?;

    collection_summary(pool, &id).await
}

pub async fn rename_collection(
    pool: &SqlitePool,
    id: &str,
    name: &str,
) -> AppResult<CollectionSummary> {
    let name = accept_collection_name(name)?;
    if collection_named(pool, &name, Some(id)).await?.is_some() {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Já existe outra coleção com esse nome.",
        ));
    }

    let affected = sqlx::query("UPDATE collections SET name = ?2 WHERE id = ?1")
        .bind(id)
        .bind(name.as_str())
        .execute(pool)
        .await?
        .rows_affected();
    if affected == 0 {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    collection_summary(pool, id).await
}

/// Archives or restores a collection (AC-AAT-organize-02).
///
/// One statement, and it touches only the `collections` row. Nothing here
/// cascades into `ideas` or `idea_collections`: archiving a collection is a
/// statement about the collection, and an idea that silently went away with it
/// would be a deletion the user never asked for.
pub async fn set_collection_status(
    pool: &SqlitePool,
    id: &str,
    status: CollectionStatus,
) -> AppResult<CollectionSummary> {
    let affected = sqlx::query("UPDATE collections SET status = ?2 WHERE id = ?1")
        .bind(id)
        .bind(status.as_str())
        .execute(pool)
        .await?
        .rows_affected();
    if affected == 0 {
        return Err(AppError::new(ErrorCode::NotFound));
    }
    collection_summary(pool, id).await
}

/// Puts an idea in a collection, or takes it out of the one it is in.
///
/// The schema allows many-to-many, the product shows one: the previous link is
/// removed in the same transaction, so an idea can never end up displaying one
/// collection while being filed under two.
pub async fn assign_collection(
    pool: &SqlitePool,
    idea_id: &str,
    collection_id: Option<&str>,
) -> AppResult<()> {
    // Proves the idea exists before anything is written, so a stale window gets
    // NotFound rather than a silent no-op.
    current_status(pool, idea_id).await?;

    if let Some(collection_id) = collection_id {
        let collection = collection_summary(pool, collection_id).await?;
        if collection.status == CollectionStatus::Archived {
            return Err(AppError::with_message(
                ErrorCode::InvalidTransition,
                "Esta coleção está arquivada. Restaure-a antes de usá-la.",
            ));
        }
    }

    let mut transaction = pool.begin().await?;
    sqlx::query("DELETE FROM idea_collections WHERE idea_id = ?1")
        .bind(idea_id)
        .execute(&mut *transaction)
        .await?;

    if let Some(collection_id) = collection_id {
        sqlx::query("INSERT INTO idea_collections (idea_id, collection_id) VALUES (?1, ?2)")
            .bind(idea_id)
            .bind(collection_id)
            .execute(&mut *transaction)
            .await?;
    }

    sqlx::query("UPDATE ideas SET updated_at = ?2 WHERE id = ?1")
        .bind(idea_id)
        .bind(Utc::now().to_rfc3339())
        .execute(&mut *transaction)
        .await?;

    transaction.commit().await?;
    Ok(())
}

/// Replaces the whole tag set of one idea (AC-AAT-organize-03).
///
/// Replacement rather than add/remove: the detail edits the set as a whole, and
/// two commands whose results depend on the order they arrive in is how a tag
/// the user deleted comes back. Tags left without any idea are removed in the
/// same transaction — a tag that labels nothing is not an option in the filter,
/// it is a leftover.
pub async fn set_idea_tags(
    pool: &SqlitePool,
    idea_id: &str,
    tags: &[String],
) -> AppResult<Vec<String>> {
    let accepted = accept_tag_set(tags)?;
    current_status(pool, idea_id).await?;

    let mut transaction = pool.begin().await?;

    sqlx::query("DELETE FROM idea_tags WHERE idea_id = ?1")
        .bind(idea_id)
        .execute(&mut *transaction)
        .await?;

    for tag in &accepted {
        let existing = sqlx::query("SELECT id FROM tags WHERE name = ?1 COLLATE NOCASE LIMIT 1")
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

        sqlx::query("INSERT INTO idea_tags (idea_id, tag_id) VALUES (?1, ?2)")
            .bind(idea_id)
            .bind(tag_id.as_str())
            .execute(&mut *transaction)
            .await?;
    }

    sqlx::query(
        "DELETE FROM tags
         WHERE NOT EXISTS (SELECT 1 FROM idea_tags it WHERE it.tag_id = tags.id)",
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query("UPDATE ideas SET updated_at = ?2 WHERE id = ?1")
        .bind(idea_id)
        .bind(Utc::now().to_rfc3339())
        .execute(&mut *transaction)
        .await?;

    transaction.commit().await?;

    load_tags(pool, idea_id).await
}

/// Every tag in use, for the filter control. Counts ideas in every lifecycle
/// state, matching what the filter can actually reach from each surface.
pub async fn list_tags(pool: &SqlitePool) -> AppResult<Vec<TagSummary>> {
    let rows = sqlx::query(
        "SELECT t.name AS name, COUNT(it.idea_id) AS idea_count
         FROM tags t
         LEFT JOIN idea_tags it ON it.tag_id = t.id
         GROUP BY t.id
         ORDER BY t.name COLLATE NOCASE ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut tags = Vec::with_capacity(rows.len());
    for row in rows {
        tags.push(TagSummary {
            name: row.try_get("name")?,
            idea_count: row.try_get("idea_count")?,
        });
    }
    Ok(tags)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn fixed_time() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 8, 10, 14, 30, 0).unwrap()
    }

    #[test]
    fn title_uses_first_non_empty_line() {
        let title = derive_title(
            "\n\n  Ideia de produto  \nsegunda linha",
            IdeaOrigin::Voice,
            fixed_time(),
        );
        assert_eq!(title, "Ideia de produto");
    }

    #[test]
    fn title_falls_back_to_origin_and_timestamp() {
        let title = derive_title("   \n  ", IdeaOrigin::Voice, fixed_time());
        assert!(
            title.starts_with("Ideia falada · "),
            "unexpected fallback: {title}"
        );
    }

    #[test]
    fn title_caps_at_the_declared_limit() {
        let long = "á".repeat(400);
        let title = derive_title(&long, IdeaOrigin::Manual, fixed_time());
        assert_eq!(title.chars().count(), TITLE_MAX_CHARS);
    }

    /// AC-AAT-library-05: the boundary names the limit it is enforcing.
    #[test]
    fn a_rejected_value_says_what_the_limit_is() {
        let empty = accept_title("   ").unwrap_err();
        assert_eq!(empty.code, ErrorCode::InvalidInput);
        assert!(empty.message.contains("vazio"), "{}", empty.message);

        let long = accept_title(&"á".repeat(TITLE_MAX_CHARS + 1)).unwrap_err();
        assert!(long.message.contains("200"), "{}", long.message);

        let text = accept_text(&"a".repeat(TEXT_MAX_CHARS + 1)).unwrap_err();
        assert!(text.message.contains("100.000"), "{}", text.message);

        // Exactly at the ceiling is accepted: the limit is inclusive, and the
        // count is in characters so an accented title is not penalised.
        assert_eq!(
            accept_title(&"á".repeat(TITLE_MAX_CHARS))
                .unwrap()
                .chars()
                .count(),
            TITLE_MAX_CHARS
        );
    }

    #[test]
    fn accepted_values_are_stored_trimmed() {
        assert_eq!(accept_title("  Ideia  ").unwrap(), "Ideia");
        assert_eq!(accept_text("\n texto \n").unwrap(), "texto");
    }

    /// AC-AAT-library-03: the two moves that must not exist.
    #[test]
    fn the_trash_is_not_a_shortcut_into_the_archive() {
        assert!(!transition_allowed(
            IdeaStatus::Trashed,
            IdeaStatus::Archived
        ));
        assert!(transition_allowed(IdeaStatus::Trashed, IdeaStatus::Active));
    }

    #[test]
    fn every_recoverable_move_is_offered() {
        for (from, to) in [
            (IdeaStatus::Active, IdeaStatus::Archived),
            (IdeaStatus::Active, IdeaStatus::Trashed),
            (IdeaStatus::Archived, IdeaStatus::Active),
            (IdeaStatus::Archived, IdeaStatus::Trashed),
            (IdeaStatus::Trashed, IdeaStatus::Active),
        ] {
            assert!(transition_allowed(from, to), "{from:?} → {to:?}");
        }
    }

    /// The wire form is what the window already expects; a rename here would
    /// silently break every status comparison in the frontend.
    #[test]
    fn the_status_wire_form_is_lowercase() {
        assert_eq!(IdeaStatus::Active.as_str(), "active");
        assert_eq!(IdeaStatus::Archived.as_str(), "archived");
        assert_eq!(IdeaStatus::Trashed.as_str(), "trashed");
        assert_eq!(
            serde_json::to_string(&IdeaStatus::Trashed).unwrap(),
            "\"trashed\""
        );
    }

    /// AC-AAT-organize-02: a rejected name says which limit it hit.
    #[test]
    fn a_collection_name_is_bounded_and_trimmed() {
        assert_eq!(accept_collection_name("  Produto  ").unwrap(), "Produto");

        let empty = accept_collection_name("   ").unwrap_err();
        assert_eq!(empty.code, ErrorCode::InvalidInput);
        assert!(empty.message.contains("vazio"), "{}", empty.message);

        let long = accept_collection_name(&"á".repeat(COLLECTION_NAME_MAX + 1)).unwrap_err();
        assert!(long.message.contains("80"), "{}", long.message);

        assert_eq!(
            accept_collection_name(&"á".repeat(COLLECTION_NAME_MAX))
                .unwrap()
                .chars()
                .count(),
            COLLECTION_NAME_MAX
        );
    }

    /// A tag the user cannot type is a tag they cannot find again.
    #[test]
    fn a_tag_is_collapsed_and_stripped_of_invisible_characters() {
        assert_eq!(normalise_tag("  nota   fiscal  ").unwrap(), "nota fiscal");
        assert_eq!(normalise_tag("fis\u{0007}cal").unwrap(), "fiscal");
        assert_eq!(normalise_tag("acentuação").unwrap(), "acentuação");

        assert_eq!(
            normalise_tag(" \u{0007} ").unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert!(normalise_tag(&"a".repeat(TAG_NAME_MAX + 1))
            .unwrap_err()
            .message
            .contains("40"));
    }

    /// The unique index is case-insensitive, so the accepted set has to be too:
    /// otherwise the second link violates the primary key mid-transaction.
    #[test]
    fn a_tag_set_is_deduplicated_ignoring_case_and_bounded() {
        let accepted = accept_tag_set(&[
            "Fiscal".to_string(),
            "fiscal".to_string(),
            " FISCAL ".to_string(),
            "produto".to_string(),
        ])
        .unwrap();
        assert_eq!(accepted, vec!["Fiscal".to_string(), "produto".to_string()]);

        let too_many = (0..=MAX_TAGS_PER_IDEA)
            .map(|index| format!("tag{index}"))
            .collect::<Vec<_>>();
        let error = accept_tag_set(&too_many).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("12"), "{}", error.message);

        // Exactly at the ceiling is accepted: the limit is inclusive.
        assert_eq!(
            accept_tag_set(&too_many[..MAX_TAGS_PER_IDEA])
                .unwrap()
                .len(),
            MAX_TAGS_PER_IDEA
        );
    }

    #[test]
    fn the_collection_status_wire_form_is_lowercase() {
        assert_eq!(CollectionStatus::Archived.as_str(), "archived");
        assert_eq!(
            serde_json::to_string(&CollectionStatus::Archived).unwrap(),
            "\"archived\""
        );
    }
}
