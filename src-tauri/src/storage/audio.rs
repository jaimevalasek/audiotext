//! The managed audio directory.
//!
//! Only kept audio lives here: a `.wav` under this directory exists because the
//! user chose Keep on a specific idea (F6, AC-AAT-data-01). Temporary capture
//! audio is elsewhere and is purged at startup, and synthesised speech never
//! arrives at all (AC-AAT-speak-05).
//!
//! Every path into the directory is built here, from a bare filename, and
//! verified to land inside it. The filenames come from our own database, which
//! is a file on a disk the user owns and can edit — so "our own data" is not a
//! reason to skip the check, it is the reason to have it.

use crate::error::{AppError, AppResult, ErrorCode};
use crate::storage::transactions::copy_atomic;
use std::path::{Path, PathBuf};

/// Ceiling on a file the window may ask to play. Five minutes of 16 kHz mono
/// PCM is under 10 MiB; this leaves generous room without letting a hand-edited
/// row make the app read an arbitrary amount into memory.
pub const KEPT_AUDIO_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// Resolves a stored filename to a path inside the managed directory.
///
/// The name must be a bare `.wav` filename. Anything with a separator, a drive
/// letter or a parent segment is refused before it touches the filesystem, and
/// the result is checked to actually sit in the directory afterwards — the two
/// checks catch different mistakes.
pub fn safe_kept_path(kept_dir: &Path, filename: &str) -> AppResult<PathBuf> {
    let trimmed = filename.trim();
    let refused = trimmed.is_empty()
        || trimmed.len() > 128
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains('\0')
        || trimmed.starts_with('.')
        || !trimmed.ends_with(".wav");

    if refused {
        tracing::warn!(target: "storage", "a stored audio name was refused by the path policy");
        return Err(AppError::with_message(
            ErrorCode::StorageReadFailed,
            "O nome do arquivo de áudio desta ideia não é válido.",
        ));
    }

    let candidate = kept_dir.join(trimmed);
    if candidate.parent() != Some(kept_dir) {
        return Err(AppError::with_message(
            ErrorCode::StorageReadFailed,
            "O arquivo de áudio desta ideia está fora do diretório gerenciado.",
        ));
    }
    Ok(candidate)
}

/// Reads a kept audio file for playback (AC-AAT-data-06).
///
/// `NotFound` is a distinct outcome from a read failure: the first means the
/// file is gone and the row should stop claiming it, the second means the disk
/// or a lock is in the way and the user should try again.
pub fn read_kept(kept_dir: &Path, filename: &str) -> AppResult<Vec<u8>> {
    let path = safe_kept_path(kept_dir, filename)?;

    let metadata = match std::fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::with_message(
                ErrorCode::NotFound,
                "O áudio desta ideia não está mais nesta máquina.",
            ))
        }
        Err(error) => return Err(AppError::from(error)),
    };

    if metadata.len() > KEPT_AUDIO_MAX_BYTES {
        return Err(AppError::with_message(
            ErrorCode::StorageReadFailed,
            "O arquivo de áudio desta ideia é grande demais para ser reproduzido.",
        ));
    }

    std::fs::read(&path).map_err(|error| {
        tracing::warn!(target: "storage", kind = ?error.kind(), "kept audio could not be read");
        AppError::with_message(
            ErrorCode::StorageReadFailed,
            "O áudio desta ideia não pôde ser lido agora. O texto continua intacto; feche o que estiver usando o arquivo e tente de novo.",
        )
    })
}

/// Removes a managed audio file, treating "already gone" as done.
///
/// A missing file is the desired end state, so it is not an error. Anything else
/// is: the caller must not report success over a file that is still there
/// (AC-AAT-data-01, AC-AAT-data-06).
pub fn remove_kept_file(path: &Path) -> AppResult<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => {
            tracing::warn!(
                target: "storage",
                kind = ?error.kind(),
                "kept audio could not be removed; the idea was left intact"
            );
            Err(AppError::with_message(
                ErrorCode::StorageWriteFailed,
                "O áudio desta ideia não pôde ser apagado agora. A ideia continua intacta; feche o que estiver usando o arquivo e tente de novo.",
            ))
        }
    }
}

/// Copies the temporary WAV into the managed directory through a staging file.
/// A torn copy is never visible under its final name.
pub fn promote_audio(source: &Path, kept_dir: &Path, idea_id: &str) -> AppResult<PathBuf> {
    let target = kept_dir.join(format!("{idea_id}.wav"));
    copy_atomic(source, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept_dir() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("audio");
        std::fs::create_dir_all(&kept).unwrap();
        (dir, kept)
    }

    /// The shapes a hand-edited `audio_filename` could take.
    #[test]
    fn a_name_that_could_leave_the_directory_is_refused() {
        let (_guard, kept) = kept_dir();

        for hostile in [
            "../../../Windows/System32/config/SAM.wav",
            "..\\..\\segredo.wav",
            "sub/dir.wav",
            "C:\\Windows\\notepad.wav",
            "",
            "   ",
            ".hidden.wav",
            "sem-extensao",
            "arquivo.exe",
        ] {
            let error = safe_kept_path(&kept, hostile).unwrap_err();
            assert_eq!(
                error.code,
                ErrorCode::StorageReadFailed,
                "aceitou {hostile:?}"
            );
        }
    }

    #[test]
    fn a_plain_name_resolves_inside_the_directory() {
        let (_guard, kept) = kept_dir();
        let path = safe_kept_path(&kept, "0f8c-1234.wav").unwrap();
        assert_eq!(path.parent().unwrap(), kept);
        assert_eq!(path.file_name().unwrap(), "0f8c-1234.wav");
    }

    #[test]
    fn a_missing_file_is_not_found_rather_than_a_read_failure() {
        let (_guard, kept) = kept_dir();
        let error = read_kept(&kept, "ausente.wav").unwrap_err();
        assert_eq!(error.code, ErrorCode::NotFound);
        assert!(error.message.contains("não está mais"), "{}", error.message);
    }

    #[test]
    fn a_kept_file_round_trips_through_read() {
        let (_guard, kept) = kept_dir();
        std::fs::write(kept.join("a.wav"), b"RIFF----WAVEfmt ").unwrap();
        assert_eq!(read_kept(&kept, "a.wav").unwrap(), b"RIFF----WAVEfmt ");
    }

    /// A missing file is the end state removal wants, so it counts as done.
    #[test]
    fn removing_a_file_that_is_already_gone_is_success() {
        let (_guard, kept) = kept_dir();
        remove_kept_file(&kept.join("nunca-existiu.wav")).unwrap();
    }

    /// The branch that decides whether a deletion may report success. A
    /// directory in the file's place makes `remove_file` fail with something
    /// that is not `NotFound`, deterministically and without a Windows lock.
    #[test]
    fn a_removal_that_fails_is_reported_rather_than_swallowed() {
        let (_guard, kept) = kept_dir();
        let occupied = kept.join("ocupado.wav");
        std::fs::create_dir(&occupied).unwrap();

        let error = remove_kept_file(&occupied).unwrap_err();
        assert_eq!(error.code, ErrorCode::StorageWriteFailed);
        assert!(
            error.message.contains("continua intacta"),
            "{}",
            error.message
        );
        assert!(occupied.exists(), "o caminho deveria continuar ocupado");
    }

    #[test]
    fn promotion_lands_the_file_under_the_idea_id() {
        let (guard, kept) = kept_dir();
        let source = guard.path().join("captura.wav");
        std::fs::write(&source, b"RIFF").unwrap();

        let promoted = promote_audio(&source, &kept, "idea-1").unwrap();
        assert_eq!(promoted, kept.join("idea-1.wav"));
        assert_eq!(std::fs::read(&promoted).unwrap(), b"RIFF");
    }
}
