//! Managed acquisition of the Whisper sidecar and its models.
//!
//! Rules that are not negotiable:
//!
//! * Nothing downloads without an explicit consent flag from the caller.
//! * Bytes stream into `<name>.part`, capped at the declared size, and are only
//!   renamed to the final path after SHA-256 matches the manifest.
//! * A checksum mismatch deletes the `.part` and leaves any previously verified
//!   asset untouched.
//! * The sidecar is invoked later by canonical path, never through a shell.

use crate::error::{AppError, AppResult, ErrorCode};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

/// Slack over the declared size before the stream is cut. A few kilobytes cover
/// benign upstream repacking; anything larger is a different file.
const SIZE_TOLERANCE_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAsset {
    pub id: String,
    pub version: String,
    pub origin: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub license: String,
    pub executable: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelAsset {
    pub id: String,
    pub label: String,
    pub origin: String,
    pub filename: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub license: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub selected: Option<String>,
    pub language: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperManifest {
    pub schema_version: u32,
    pub runtime: RuntimeAsset,
    pub models: Vec<ModelAsset>,
    pub selection: Selection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetState {
    Missing,
    Installed,
    /// Present on disk but the checksum no longer matches the manifest.
    Corrupted,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetStatus {
    pub id: String,
    pub label: String,
    pub state: AssetState,
    pub size_bytes: u64,
    pub license: String,
}

pub struct ModelStore {
    manifest: WhisperManifest,
    root: PathBuf,
    client: reqwest::Client,
}

impl ModelStore {
    /// Reads the manifest that ships as a bundled resource.
    pub fn load(manifest_path: &Path, root: &Path) -> AppResult<Self> {
        let raw = std::fs::read_to_string(manifest_path).map_err(|error| {
            tracing::error!(target: "models", kind = ?error.kind(), "provider manifest unreadable");
            AppError::with_message(
                ErrorCode::ModelMissing,
                "O manifesto de providers não foi encontrado na instalação.",
            )
        })?;
        Self::from_str(&raw, root)
    }

    pub fn from_str(raw: &str, root: &Path) -> AppResult<Self> {
        let manifest: WhisperManifest = serde_json::from_str(raw).map_err(|error| {
            tracing::error!(target: "models", error = %error, "provider manifest is malformed");
            AppError::with_message(
                ErrorCode::ModelCorrupted,
                "O manifesto de providers está inválido.",
            )
        })?;
        if manifest.schema_version != 1 {
            return Err(AppError::with_message(
                ErrorCode::ModelCorrupted,
                "O manifesto de providers usa uma versão não suportada.",
            ));
        }
        Ok(Self {
            manifest,
            root: root.to_path_buf(),
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::limited(5))
                .timeout(std::time::Duration::from_secs(60 * 30))
                .build()
                .map_err(|error| {
                    tracing::error!(target: "models", error = %error, "http client build failed");
                    AppError::new(ErrorCode::Internal)
                })?,
        })
    }

    pub fn manifest(&self) -> &WhisperManifest {
        &self.manifest
    }

    fn runtime_dir(&self) -> PathBuf {
        self.root
            .join("whisper")
            .join(&self.manifest.runtime.version)
    }

    /// Canonical path of the sidecar executable.
    pub fn executable_path(&self) -> PathBuf {
        self.runtime_dir().join(&self.manifest.runtime.executable)
    }

    pub fn model_path(&self, model: &ModelAsset) -> PathBuf {
        self.root.join("whisper").join(&model.filename)
    }

    /// The model the app will actually use: the benchmark selection when it is
    /// recorded, otherwise the smallest candidate so a first run has a default.
    pub fn active_model(&self) -> Option<&ModelAsset> {
        if let Some(selected) = self.manifest.selection.selected.as_deref() {
            if let Some(found) = self.manifest.models.iter().find(|m| m.id == selected) {
                return Some(found);
            }
            tracing::warn!(target: "models", "selected model id is absent from the manifest");
        }
        self.manifest
            .models
            .iter()
            .min_by_key(|model| model.size_bytes)
    }

    pub fn language(&self) -> &str {
        &self.manifest.selection.language
    }

    /// Verifies presence and integrity without downloading anything.
    pub fn status(&self) -> Vec<AssetStatus> {
        let mut statuses = vec![AssetStatus {
            id: self.manifest.runtime.id.clone(),
            label: format!("whisper-cli {}", self.manifest.runtime.version),
            state: verify_file(&self.executable_path(), None),
            size_bytes: self.manifest.runtime.size_bytes,
            license: self.manifest.runtime.license.clone(),
        }];

        for model in &self.manifest.models {
            statuses.push(AssetStatus {
                id: model.id.clone(),
                label: model.label.clone(),
                state: verify_file(&self.model_path(model), Some(&model.sha256)),
                size_bytes: model.size_bytes,
                license: model.license.clone(),
            });
        }
        statuses
    }

    /// True when the sidecar and the active model are both usable right now.
    pub fn is_ready(&self) -> bool {
        let runtime_ok = self.executable_path().is_file();
        let model_ok = self
            .active_model()
            .map(|model| {
                verify_file(&self.model_path(model), Some(&model.sha256)) == AssetState::Installed
            })
            .unwrap_or(false);
        runtime_ok && model_ok
    }

    /// Downloads and promotes the active model. `consented` must carry an
    /// explicit user decision: this function never assumes it.
    pub async fn install_active_model(&self, consented: bool) -> AppResult<PathBuf> {
        if !consented {
            return Err(AppError::with_message(
                ErrorCode::InvalidInput,
                "O download do modelo exige consentimento explícito.",
            ));
        }
        let model = self
            .active_model()
            .ok_or_else(|| AppError::new(ErrorCode::ModelMissing))?;
        let target = self.model_path(model);
        if verify_file(&target, Some(&model.sha256)) == AssetState::Installed {
            return Ok(target);
        }
        self.download_verified(&model.origin, &target, model.size_bytes, &model.sha256)
            .await?;
        Ok(target)
    }

    /// Downloads the sidecar archive and extracts only the expected executable.
    pub async fn install_runtime(&self, consented: bool) -> AppResult<PathBuf> {
        if !consented {
            return Err(AppError::with_message(
                ErrorCode::InvalidInput,
                "O download do runtime exige consentimento explícito.",
            ));
        }
        let executable = self.executable_path();
        if executable.is_file() {
            return Ok(executable);
        }

        let runtime = &self.manifest.runtime;
        let archive = self.runtime_dir().join("whisper-runtime.zip");
        self.download_verified(
            &runtime.origin,
            &archive,
            runtime.size_bytes,
            &runtime.sha256,
        )
        .await?;

        extract_executable(&archive, &runtime.executable, &self.runtime_dir())?;
        // The archive has served its purpose; keeping it doubles disk use.
        let _ = std::fs::remove_file(&archive);

        if !executable.is_file() {
            return Err(AppError::with_message(
                ErrorCode::ModelCorrupted,
                "O pacote do transcritor não contém o executável esperado.",
            ));
        }
        Ok(executable)
    }

    /// The one sentence shown when a download is attempted by id without an
    /// explicit decision. Shared by the two entry points that can start one, so
    /// neither can drift into accepting what the other refuses.
    fn require_download_consent(consented: bool) -> AppResult<()> {
        if consented {
            return Ok(());
        }
        Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "O download exige consentimento explícito.",
        ))
    }

    /// The asset the manifest declares under this id.
    fn asset_target(&self, asset_id: &str) -> AppResult<PathBuf> {
        if asset_id == self.manifest.runtime.id {
            return Ok(self.executable_path());
        }
        self.manifest
            .models
            .iter()
            .find(|model| model.id == asset_id)
            .map(|model| self.model_path(model))
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))
    }

    /// Where this asset is fetched from, so consent can name it
    /// (AC-AAT-providers-03).
    pub fn origin_of(&self, asset_id: &str) -> String {
        if asset_id == self.manifest.runtime.id {
            return self.manifest.runtime.origin.clone();
        }
        self.manifest
            .models
            .iter()
            .find(|model| model.id == asset_id)
            .map(|model| model.origin.clone())
            .unwrap_or_default()
    }

    /// Bytes this asset actually occupies right now. Zero when it is not here —
    /// which is a different statement from the declared size, and the one the
    /// user is asking when they look at a Settings row (AC-AAT-providers-01).
    pub fn installed_bytes(&self, asset_id: &str) -> u64 {
        let Ok(path) = self.asset_target(asset_id) else {
            return 0;
        };
        if asset_id == self.manifest.runtime.id {
            // The runtime is a directory: the executable plus its DLLs.
            return directory_bytes(&self.runtime_dir());
        }
        std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    }

    /// Re-checks one asset against the manifest, reading it from disk
    /// (AC-AAT-providers-03).
    pub fn verify_asset(&self, asset_id: &str) -> AppResult<AssetState> {
        if asset_id == self.manifest.runtime.id {
            return Ok(verify_file(&self.executable_path(), None));
        }
        let model = self
            .manifest
            .models
            .iter()
            .find(|model| model.id == asset_id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
        Ok(verify_file(&self.model_path(model), Some(&model.sha256)))
    }

    /// Installs one asset by id, reporting progress as bytes arrive.
    pub async fn install_asset(
        &self,
        asset_id: &str,
        consented: bool,
        progress: &ProgressSink,
    ) -> AppResult<()> {
        Self::require_download_consent(consented)?;

        if asset_id == self.manifest.runtime.id {
            self.install_runtime_with_progress(progress).await?;
            return Ok(());
        }

        let model = self
            .manifest
            .models
            .iter()
            .find(|model| model.id == asset_id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
        let target = self.model_path(model);
        if verify_file(&target, Some(&model.sha256)) == AssetState::Installed {
            return Ok(());
        }
        self.download_verified_with_progress(
            &model.origin,
            &target,
            model.size_bytes,
            &model.sha256,
            progress,
        )
        .await
    }

    /// Removes and installs again. The order matters: a corrupted asset must be
    /// gone before its replacement starts arriving, so a failed repair cannot
    /// leave the old bytes looking like the new ones.
    ///
    /// Consent is checked before the removal rather than inside the install that
    /// follows it. Refusing after deleting is not a refusal: it is a repair that
    /// destroyed the asset it was asked to fix, and the user would be left with
    /// nothing installed and a download they never authorised as the only way
    /// back (AC-AAT-providers-03).
    pub async fn repair_asset(
        &self,
        asset_id: &str,
        consented: bool,
        progress: &ProgressSink,
    ) -> AppResult<()> {
        Self::require_download_consent(consented)?;
        self.remove(asset_id)?;
        self.install_asset(asset_id, consented, progress).await
    }

    /// Deletes an asset. Used by Remove and as the first half of Repair.
    pub fn remove(&self, asset_id: &str) -> AppResult<()> {
        if asset_id == self.manifest.runtime.id {
            let dir = self.runtime_dir();
            if dir.exists() {
                std::fs::remove_dir_all(&dir)?;
            }
            return Ok(());
        }
        let model = self
            .manifest
            .models
            .iter()
            .find(|model| model.id == asset_id)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
        let path = self.model_path(model);
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    /// The sidecar, with progress. `install_runtime` is this without a sink.
    async fn install_runtime_with_progress(&self, progress: &ProgressSink) -> AppResult<PathBuf> {
        let executable = self.executable_path();
        if executable.is_file() {
            return Ok(executable);
        }

        let runtime = &self.manifest.runtime;
        let archive = self.runtime_dir().join("whisper-runtime.zip");
        self.download_verified_with_progress(
            &runtime.origin,
            &archive,
            runtime.size_bytes,
            &runtime.sha256,
            progress,
        )
        .await?;

        extract_executable(&archive, &runtime.executable, &self.runtime_dir())?;
        let _ = std::fs::remove_file(&archive);

        if !executable.is_file() {
            return Err(AppError::with_message(
                ErrorCode::ModelCorrupted,
                "O pacote do transcritor não contém o executável esperado.",
            ));
        }
        Ok(executable)
    }

    async fn download_verified(
        &self,
        url: &str,
        target: &Path,
        expected_size: u64,
        expected_sha256: &str,
    ) -> AppResult<()> {
        self.download_verified_with_progress(url, target, expected_size, expected_sha256, &silent())
            .await
    }

    async fn download_verified_with_progress(
        &self,
        url: &str,
        target: &Path,
        expected_size: u64,
        expected_sha256: &str,
        progress: &ProgressSink,
    ) -> AppResult<()> {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let staging = target.with_extension("part");
        // A leftover .part from an interrupted run is never resumed: partial
        // bytes of unknown provenance are exactly what the checksum defends
        // against.
        let _ = std::fs::remove_file(&staging);

        let response = self.client.get(url).send().await.map_err(network_error)?;
        if !response.status().is_success() {
            tracing::warn!(target: "models", status = response.status().as_u16(), "download rejected");
            return Err(AppError::with_message(
                ErrorCode::ModelMissing,
                "A origem do modelo recusou o download.",
            ));
        }

        let limit = expected_size + SIZE_TOLERANCE_BYTES;
        let mut written: u64 = 0;
        let mut hasher = Sha256::new();
        let mut file = tokio::fs::File::create(&staging).await?;
        let mut stream = response.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(network_error)?;
            written += chunk.len() as u64;
            if written > limit {
                drop(file);
                let _ = std::fs::remove_file(&staging);
                return Err(AppError::with_message(
                    ErrorCode::ModelCorrupted,
                    "O download excedeu o tamanho declarado no manifesto.",
                ));
            }
            hasher.update(&chunk);
            file.write_all(&chunk).await?;
            progress(written, expected_size);
        }

        file.flush().await?;
        file.sync_all().await?;
        drop(file);

        let digest = hex::encode(hasher.finalize());
        if !digest.eq_ignore_ascii_case(expected_sha256) {
            let _ = std::fs::remove_file(&staging);
            tracing::error!(target: "models", "checksum mismatch; staged file discarded");
            return Err(AppError::with_message(
                ErrorCode::ModelCorrupted,
                "O arquivo baixado não corresponde ao checksum publicado e foi descartado.",
            ));
        }

        std::fs::rename(&staging, target)?;
        Ok(())
    }
}

/// Called with `(received, declared)` as bytes arrive.
///
/// A trait object rather than a generic parameter: the download is called from
/// four places, and monomorphising the whole path for a closure that only emits
/// an event buys nothing.
pub type ProgressSink = dyn Fn(u64, u64) + Send + Sync;

/// The sink used when nobody is watching.
pub fn silent() -> Box<ProgressSink> {
    Box::new(|_, _| {})
}

/// Total bytes of the files directly inside a directory. Used for the runtime,
/// which is an executable plus its DLLs rather than one file.
fn directory_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len())
        .sum()
}

fn network_error(error: reqwest::Error) -> AppError {
    tracing::warn!(target: "models", timeout = error.is_timeout(), "download transport failed");
    AppError::with_message(
        ErrorCode::ModelMissing,
        "Não foi possível baixar o arquivo. Verifique a conexão e tente novamente.",
    )
}

/// `expected_sha256 == None` checks presence only, which is what the extracted
/// executable allows: its integrity was proven on the archive it came from.
fn verify_file(path: &Path, expected_sha256: Option<&str>) -> AssetState {
    if !path.is_file() {
        return AssetState::Missing;
    }
    let Some(expected) = expected_sha256 else {
        return AssetState::Installed;
    };
    match sha256_of(path) {
        Ok(digest) if digest.eq_ignore_ascii_case(expected) => AssetState::Installed,
        Ok(_) => AssetState::Corrupted,
        Err(_) => AssetState::Corrupted,
    }
}

pub fn sha256_of(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 256];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Extracts a single named entry. Entry names are matched on their file name
/// only and written into `destination` directly, so a crafted archive cannot
/// escape the directory through `..` or an absolute path.
fn extract_executable(archive: &Path, executable: &str, destination: &Path) -> AppResult<()> {
    std::fs::create_dir_all(destination)?;
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|error| {
        tracing::error!(target: "models", error = %error, "runtime archive unreadable");
        AppError::with_message(
            ErrorCode::ModelCorrupted,
            "O pacote do transcritor está corrompido.",
        )
    })?;

    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|error| {
            tracing::error!(target: "models", error = %error, "archive entry unreadable");
            AppError::new(ErrorCode::ModelCorrupted)
        })?;
        if !entry.is_file() {
            continue;
        }
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let Some(file_name) = name.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        // whisper-cli.exe plus the DLLs it links against.
        let wanted = file_name == executable
            || file_name.ends_with(".dll")
            || file_name.ends_with(".exe") && file_name.starts_with("whisper");
        if !wanted {
            continue;
        }

        let target = destination.join(file_name);
        let mut output = std::fs::File::create(&target)?;
        std::io::copy(&mut entry, &mut output)?;
        output.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = include_str!("../resources/providers/whisper.json");

    #[test]
    fn shipped_manifest_parses() {
        let store = ModelStore::from_str(MANIFEST, Path::new("/tmp/models")).unwrap();
        assert_eq!(store.manifest().schema_version, 1);
        assert_eq!(store.manifest().runtime.version, "v1.9.2");
        assert_eq!(store.language(), "pt");
        assert_eq!(store.manifest().models.len(), 2);
    }

    #[test]
    fn every_pin_carries_a_full_sha256_and_a_license() {
        let store = ModelStore::from_str(MANIFEST, Path::new("/tmp/models")).unwrap();
        let runtime = &store.manifest().runtime;
        assert_eq!(
            runtime.sha256.len(),
            64,
            "runtime checksum must be a full sha256"
        );
        assert!(!runtime.license.is_empty());
        assert!(runtime.size_bytes > 0);

        for model in &store.manifest().models {
            assert_eq!(
                model.sha256.len(),
                64,
                "{} checksum must be a full sha256",
                model.id
            );
            assert!(!model.license.is_empty(), "{} needs a license", model.id);
            assert!(model.size_bytes > 0, "{} needs a declared size", model.id);
            assert!(
                model.origin.starts_with("https://"),
                "{} must be fetched over https",
                model.id
            );
        }
    }

    #[test]
    fn active_model_defaults_to_the_smallest_candidate_until_the_benchmark_decides() {
        let store = ModelStore::from_str(MANIFEST, Path::new("/tmp/models")).unwrap();
        assert!(store.manifest().selection.selected.is_none());
        assert_eq!(store.active_model().unwrap().id, "ggml-small-q5_1");
    }

    #[tokio::test]
    async fn install_refuses_without_consent() {
        let store = ModelStore::from_str(MANIFEST, Path::new("/tmp/models")).unwrap();
        let error = store.install_active_model(false).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);

        let error = store.install_runtime(false).await.unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn missing_file_reports_missing_not_corrupted() {
        assert_eq!(
            verify_file(Path::new("does-not-exist.bin"), Some("00")),
            AssetState::Missing
        );
    }
}
