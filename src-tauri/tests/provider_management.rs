//! Provider management — AC-AAT-providers-02, -03 and -04.
//!
//! Against a real model store rooted in a temporary directory and a real
//! `SecretStore` implementation. Nothing here reaches the network: the download
//! path itself is covered by the checksum and size rules below, exercised
//! through the store's own refusals, and by the manual smoke in
//! `tests/e2e/providers.e2e.ts`.

use aioson_audiotext_lib::error::ErrorCode;
use aioson_audiotext_lib::model_store::{silent, AssetState, ModelStore};
use aioson_audiotext_lib::providers::secrets::{MemorySecretStore, SecretStore, LLM_ACCOUNT};
use std::path::Path;

const MANIFEST: &str = include_str!("../resources/providers/whisper.json");

fn store(root: &Path) -> ModelStore {
    ModelStore::from_str(MANIFEST, root).expect("manifest parses")
}

// ---------------------------------------------------------------------------
// AC-AAT-providers-03 — consent, checksum, verify, repair, remove
// ---------------------------------------------------------------------------

/// Consent is a parameter, not an assumption. Every entry point refuses without
/// it, and refusing writes nothing.
#[tokio::test]
async fn nothing_downloads_without_explicit_consent() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = store(dir.path());

    for asset in store.status() {
        let error = store
            .install_asset(&asset.id, false, &silent())
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput, "{}", asset.id);
        assert!(error.message.contains("consentimento"), "{}", error.message);
    }

    // The directory is still empty: a refusal is not a partial install.
    assert_eq!(
        std::fs::read_dir(dir.path())
            .expect("read models dir")
            .count(),
        0
    );
}

#[tokio::test]
async fn repair_refuses_without_consent_too_and_keeps_what_is_there() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = store(dir.path());
    let model = store.active_model().expect("a model in the manifest");
    let path = store.model_path(model);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&path, b"bytes que ja estavam aqui").expect("seed file");

    let error = store
        .repair_asset(&model.id, false, &silent())
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);

    // Repair removes before it installs, so a refusal after the removal would
    // be a repair that deleted the user's model. It must not have run at all —
    // the file the user already had is still there.
    assert!(
        path.exists(),
        "repair removeu o arquivo antes de checar o consentimento"
    );
    assert_eq!(
        std::fs::read(&path).expect("ler o arquivo preservado"),
        b"bytes que ja estavam aqui".to_vec(),
        "repair trocou os bytes do modelo que disse ter recusado"
    );
}

#[tokio::test]
async fn an_unknown_asset_id_is_not_found_rather_than_a_silent_no_op() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = store(dir.path());

    assert_eq!(
        store.verify_asset("nao-existe").unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(
        store.remove("nao-existe").unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(
        store
            .install_asset("nao-existe", true, &silent())
            .await
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
}

/// Verify reads the bytes and compares them with the manifest. The three states
/// are distinguishable, which is what makes Repair an offer the user can act on.
#[tokio::test]
async fn verify_distinguishes_missing_from_corrupted_from_installed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = store(dir.path());
    let model = store.active_model().expect("a model").clone();
    let path = store.model_path(&model);

    assert_eq!(
        store.verify_asset(&model.id).expect("verify"),
        AssetState::Missing
    );

    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&path, b"conteudo que nao bate com o checksum").expect("write");
    assert_eq!(
        store.verify_asset(&model.id).expect("verify"),
        AssetState::Corrupted
    );
    // A corrupted asset is not silently treated as usable.
    assert!(!store.is_ready());

    store.remove(&model.id).expect("remove");
    assert!(!path.exists());
    assert_eq!(
        store.verify_asset(&model.id).expect("verify"),
        AssetState::Missing
    );
}

#[tokio::test]
async fn the_size_on_disk_is_reported_separately_from_the_declared_size() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = store(dir.path());
    let model = store.active_model().expect("a model").clone();

    assert_eq!(store.installed_bytes(&model.id), 0);

    let path = store.model_path(&model);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&path, vec![0_u8; 4096]).expect("write");

    assert_eq!(store.installed_bytes(&model.id), 4096);
    assert_ne!(
        store.installed_bytes(&model.id),
        model.size_bytes,
        "o tamanho local não deve ser o declarado"
    );
}

/// Consent has to be *about* something: the origin travels to the dialog.
#[tokio::test]
async fn every_asset_names_an_https_origin_for_the_consent_dialog() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = store(dir.path());

    for asset in store.status() {
        let origin = store.origin_of(&asset.id);
        assert!(
            origin.starts_with("https://"),
            "{} não declara uma origem https: {origin}",
            asset.id
        );
        assert!(!asset.license.is_empty(), "{} sem licença", asset.id);
        assert!(asset.size_bytes > 0, "{} sem tamanho declarado", asset.id);
    }
}

// ---------------------------------------------------------------------------
// AC-AAT-providers-04 — degradation
// ---------------------------------------------------------------------------

/// Without the model, the app must say so rather than pretend to be ready. This
/// is the difference between "install the transcriber" and a capture that fails
/// after the user has already spoken.
#[tokio::test]
async fn an_empty_installation_reports_not_ready_instead_of_pretending() {
    let dir = tempfile::tempdir().expect("temp dir");
    let store = store(dir.path());

    assert!(!store.is_ready());
    for asset in store.status() {
        assert_eq!(asset.state, AssetState::Missing, "{}", asset.id);
    }
}

// ---------------------------------------------------------------------------
// AC-AAT-providers-02 — credentials
// ---------------------------------------------------------------------------

/// Create, read presence, replace, revoke. The store is the memory
/// implementation the boundary tests use, so running this suite never leaves a
/// credential behind on the developer's Windows account.
#[test]
fn a_credential_is_created_replaced_and_revoked() {
    let secrets = MemorySecretStore::new();

    assert!(secrets.read(LLM_ACCOUNT).expect("read").is_none());

    secrets.store(LLM_ACCOUNT, "sk-primeira").expect("store");
    assert_eq!(
        secrets.read(LLM_ACCOUNT).expect("read").as_deref(),
        Some("sk-primeira")
    );

    // Replacing is a write, not a delete followed by a write: there is no window
    // in which the provider has no credential at all.
    secrets.store(LLM_ACCOUNT, "sk-segunda").expect("replace");
    assert_eq!(
        secrets.read(LLM_ACCOUNT).expect("read").as_deref(),
        Some("sk-segunda")
    );

    secrets.delete(LLM_ACCOUNT).expect("revoke");
    assert!(secrets.read(LLM_ACCOUNT).expect("read").is_none());

    // Revoking something that is not there is the end state, not an error.
    secrets.delete(LLM_ACCOUNT).expect("revoke again");
}

/// A pasted document is not a credential. The limit is enforced by the store
/// itself, so no caller can bypass it by reaching for a different entry point.
#[test]
fn a_secret_outside_the_declared_limits_is_refused_by_the_store() {
    let secrets = MemorySecretStore::new();

    for refused in ["", "   ", &"k".repeat(513)] {
        let error = secrets.store(LLM_ACCOUNT, refused).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("512"), "{}", error.message);
    }
    // Nothing was stored by a refused write.
    assert!(secrets.read(LLM_ACCOUNT).expect("read").is_none());

    // Exactly at the ceiling is accepted.
    secrets.store(LLM_ACCOUNT, &"k".repeat(512)).expect("store");
}
