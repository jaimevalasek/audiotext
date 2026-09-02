//! Atomic file writes.
//!
//! Every path in this app that puts bytes on disk has the same requirement: a
//! reader must see either the previous file or the complete new one, never a
//! torn one, and a failure anywhere must leave nothing behind under the final
//! name (AC-AAT-data-05).
//!
//! That is three steps — write to a staging name, flush it, rename over the
//! target — and getting one of them wrong is invisible until the machine loses
//! power. It lives here once instead of at every call site.

use crate::error::AppResult;
use std::path::{Path, PathBuf};

/// Suffix for a file that is not yet under its final name. Anything with this
/// extension is debris from an interrupted write and may be removed.
pub const STAGING_SUFFIX: &str = "part";

fn staging_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(STAGING_SUFFIX);
    target.with_file_name(name)
}

/// Flushes a file's buffers to the device.
///
/// Opened for writing on purpose: `sync_all` is `FlushFileBuffers` on Windows,
/// which needs `GENERIC_WRITE` on the handle. A read-only handle fails with
/// access denied, which is how every Keep save used to fail.
fn flush_to_disk(path: &Path) -> AppResult<()> {
    let file = std::fs::OpenOptions::new().write(true).open(path)?;
    file.sync_all()?;
    Ok(())
}

/// Writes bytes so the target is never visible half-written.
pub fn write_atomic(target: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let staging = staging_path(target);
    std::fs::write(&staging, bytes)?;
    flush_to_disk(&staging)?;
    std::fs::rename(&staging, target)?;
    Ok(())
}

/// Copies a file the same way.
pub fn copy_atomic(source: &Path, target: &Path) -> AppResult<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let staging = staging_path(target);
    std::fs::copy(source, &staging)?;
    flush_to_disk(&staging)?;
    std::fs::rename(&staging, target)?;
    Ok(())
}

/// Files written as part of an operation that can still fail.
///
/// A restore writes audio files and then commits a database transaction. If the
/// transaction fails, those files must not survive — otherwise the next restore
/// of the same package finds them already there and reports a conflict that the
/// user never caused. Rollback happens on drop, so an early `?` cannot skip it.
#[derive(Debug, Default)]
pub struct StagedFiles {
    paths: Vec<PathBuf>,
    committed: bool,
}

impl StagedFiles {
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes one file and remembers it until the operation commits.
    pub fn write(&mut self, target: &Path, bytes: &[u8]) -> AppResult<()> {
        write_atomic(target, bytes)?;
        self.paths.push(target.to_path_buf());
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.paths.len()
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// The operation succeeded; the files stay.
    pub fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for StagedFiles {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        for path in &self.paths {
            if let Err(error) = std::fs::remove_file(path) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(
                        target: "storage",
                        kind = ?error.kind(),
                        "a staged file could not be rolled back"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_leaves_no_staging_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("library.json");

        write_atomic(&target, b"conteudo").unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"conteudo");
        assert!(!staging_path(&target).exists());
    }

    #[test]
    fn a_write_replaces_the_previous_content_whole() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("library.json");

        write_atomic(&target, b"primeiro").unwrap();
        write_atomic(&target, b"segundo").unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"segundo");
    }

    #[test]
    fn a_copy_goes_through_staging_and_lands_complete() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("origem.wav");
        std::fs::write(&source, b"RIFF----WAVE").unwrap();
        let target = dir.path().join("destino").join("copia.wav");

        copy_atomic(&source, &target).unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"RIFF----WAVE");
        assert!(!staging_path(&target).exists());
    }

    /// The property the restore path depends on: dropping without committing
    /// removes everything that was written.
    #[test]
    fn staged_files_are_removed_when_the_operation_does_not_commit() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("a.wav");
        let second = dir.path().join("b.wav");

        {
            let mut staged = StagedFiles::new();
            staged.write(&first, b"a").unwrap();
            staged.write(&second, b"b").unwrap();
            assert_eq!(staged.len(), 2);
        }

        assert!(!first.exists(), "o arquivo a.wav sobreviveu ao rollback");
        assert!(!second.exists(), "o arquivo b.wav sobreviveu ao rollback");
    }

    #[test]
    fn committed_files_survive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");

        {
            let mut staged = StagedFiles::new();
            staged.write(&path, b"a").unwrap();
            staged.commit();
        }

        assert!(path.exists());
    }
}
