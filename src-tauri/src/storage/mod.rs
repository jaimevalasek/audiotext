//! Local persistence. Only Rust touches SQLite and the managed audio directory.

pub mod audio;
pub mod backup;
pub mod library;
pub mod search;
pub mod transactions;

use crate::error::{AppError, AppResult, ErrorCode};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Everything the app writes lives under one root so backup, uninstall and
/// "does the installer preserve my data" all have a single answer.
#[derive(Debug, Clone)]
pub struct StorageRoot {
    root: PathBuf,
}

impl StorageRoot {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    pub fn database_path(&self) -> PathBuf {
        self.root.join("audiotext.sqlite")
    }

    /// Audio kept by an explicit per-item Keep. Never holds TTS output.
    pub fn kept_audio_dir(&self) -> PathBuf {
        self.root.join("audio")
    }

    /// Temporary capture audio. Emptied on startup: a crash must not leave a
    /// recording behind that the user believes was discarded.
    pub fn temp_audio_dir(&self) -> PathBuf {
        self.root.join("tmp-audio")
    }

    pub fn models_dir(&self) -> PathBuf {
        self.root.join("models")
    }

    /// Where an exported package lands.
    ///
    /// Inside the app's own data root rather than somewhere the user picks: the
    /// V1 has no file dialog, and a destination the app invents outside its own
    /// storage would be writing where it was never given permission to.
    pub fn exports_dir(&self) -> PathBuf {
        self.root.join("exports")
    }

    /// Local event log. Allowlisted fields only — never content
    /// (AC-AAT-data-02).
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn prepare(&self) -> AppResult<()> {
        for dir in [
            self.root.clone(),
            self.kept_audio_dir(),
            self.temp_audio_dir(),
            self.models_dir(),
            self.exports_dir(),
            self.logs_dir(),
        ] {
            std::fs::create_dir_all(&dir)?;
        }
        self.purge_temp_audio();
        Ok(())
    }

    /// Best effort: a file locked by another process must not block startup,
    /// but it also must not be reported as removed.
    pub fn purge_temp_audio(&self) {
        let dir = self.temp_audio_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        for entry in entries.flatten() {
            if let Err(error) = std::fs::remove_file(entry.path()) {
                tracing::warn!(
                    target: "storage",
                    kind = ?error.kind(),
                    "leftover temporary audio could not be removed at startup"
                );
            }
        }
    }
}

/// Opens the pool, enabling WAL and foreign keys, and applies migrations.
pub async fn open_pool(database_path: &Path) -> AppResult<SqlitePool> {
    let url = format!("sqlite://{}", database_path.to_string_lossy());
    let options = SqliteConnectOptions::from_str(&url)
        .map_err(|error| {
            tracing::error!(target: "storage", error = %error, "invalid database url");
            AppError::new(ErrorCode::StorageWriteFailed)
        })?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .synchronous(sqlx::sqlite::SqliteSynchronous::Full)
        .busy_timeout(std::time::Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|error| {
            tracing::error!(target: "storage", error = %error, "migration failed");
            AppError::new(ErrorCode::StorageWriteFailed)
        })?;

    Ok(pool)
}
