//! Secret storage.
//!
//! The API key never reaches the webview, SQLite, the backup package or a log
//! line. It goes into the Windows Credential Manager and comes back out only
//! inside the request builder in `providers::llm`. The UI is told *whether* a
//! key exists, never what it is.

use crate::error::{AppError, AppResult, ErrorCode};
use std::collections::HashMap;
use std::sync::Mutex;

/// Credential Manager service name. Changing it orphans every stored key, so it
/// is a constant rather than something derived from a path or a version.
pub const SECRET_SERVICE: &str = "AIOSON AudioText";

/// The single account this version stores. V1 allows one provider per category,
/// so there is one key, not a keyed set.
pub const LLM_ACCOUNT: &str = "llm-api-key";

/// Long enough for every token format in use, short enough that a pasted
/// document is rejected instead of being written into the credential store.
pub const SECRET_MAX_CHARS: usize = 512;

pub trait SecretStore: Send + Sync {
    fn store(&self, account: &str, secret: &str) -> AppResult<()>;
    /// `Ok(None)` means "no key was ever saved", which is a normal state and not
    /// an error the user has to recover from.
    fn read(&self, account: &str) -> AppResult<Option<String>>;
    fn delete(&self, account: &str) -> AppResult<()>;
}

/// Rejects a secret before it reaches any store. Applied by both
/// implementations so a test cannot accidentally accept what production would
/// refuse.
fn validate_secret(secret: &str) -> AppResult<()> {
    let trimmed = secret.trim();
    if trimmed.is_empty() || trimmed.chars().count() > SECRET_MAX_CHARS {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "A chave precisa ter entre 1 e 512 caracteres.",
        ));
    }
    Ok(())
}

pub struct KeyringStore {
    service: String,
}

impl KeyringStore {
    pub fn new() -> Self {
        Self {
            service: SECRET_SERVICE.to_string(),
        }
    }

    fn entry(&self, account: &str) -> AppResult<keyring::Entry> {
        keyring::Entry::new(&self.service, account).map_err(|error| {
            // The error type never contains the secret, but it can name the
            // account, so it stays in the local trace and out of the UI.
            tracing::error!(target: "secrets", error = %error, "credential entry could not be opened");
            AppError::new(ErrorCode::SecretStoreFailed)
        })
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for KeyringStore {
    fn store(&self, account: &str, secret: &str) -> AppResult<()> {
        validate_secret(secret)?;
        self.entry(account)?
            .set_password(secret.trim())
            .map_err(|error| {
                tracing::error!(target: "secrets", error = %error, "credential could not be written");
                AppError::new(ErrorCode::SecretStoreFailed)
            })
    }

    fn read(&self, account: &str) -> AppResult<Option<String>> {
        match self.entry(account)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => {
                tracing::error!(target: "secrets", error = %error, "credential could not be read");
                Err(AppError::new(ErrorCode::SecretStoreFailed))
            }
        }
    }

    fn delete(&self, account: &str) -> AppResult<()> {
        match self.entry(account)?.delete_credential() {
            // Deleting what is not there is the state the caller asked for.
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => {
                tracing::error!(target: "secrets", error = %error, "credential could not be removed");
                Err(AppError::new(ErrorCode::SecretStoreFailed))
            }
        }
    }
}

/// In-process store for tests.
///
/// It is not behind `cfg(test)` because `tests/llm_boundary.rs` is a separate
/// crate and could not see it otherwise. It is never wired into `run()`: the
/// only construction site outside tests would be `initialise_with_secrets`,
/// which every caller passes a store to explicitly.
#[derive(Debug, Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<String, String>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecretStore {
    fn store(&self, account: &str, secret: &str) -> AppResult<()> {
        validate_secret(secret)?;
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| AppError::new(ErrorCode::SecretStoreFailed))?;
        entries.insert(account.to_string(), secret.trim().to_string());
        Ok(())
    }

    fn read(&self, account: &str) -> AppResult<Option<String>> {
        let entries = self
            .entries
            .lock()
            .map_err(|_| AppError::new(ErrorCode::SecretStoreFailed))?;
        Ok(entries.get(account).cloned())
    }

    fn delete(&self, account: &str) -> AppResult<()> {
        let mut entries = self
            .entries
            .lock()
            .map_err(|_| AppError::new(ErrorCode::SecretStoreFailed))?;
        entries.remove(account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_secret_round_trips_and_can_be_removed() {
        let store = MemorySecretStore::new();
        assert!(store.read(LLM_ACCOUNT).unwrap().is_none());

        store.store(LLM_ACCOUNT, "  sk-exemplo  ").unwrap();
        // Trimmed on the way in: a trailing newline from a paste is not part of
        // the credential.
        assert_eq!(
            store.read(LLM_ACCOUNT).unwrap().as_deref(),
            Some("sk-exemplo")
        );

        store.delete(LLM_ACCOUNT).unwrap();
        assert!(store.read(LLM_ACCOUNT).unwrap().is_none());
    }

    #[test]
    fn deleting_a_missing_secret_is_not_an_error() {
        let store = MemorySecretStore::new();
        store.delete(LLM_ACCOUNT).unwrap();
    }

    #[test]
    fn an_empty_or_oversized_secret_is_refused() {
        let store = MemorySecretStore::new();
        assert_eq!(
            store.store(LLM_ACCOUNT, "   ").unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            store
                .store(LLM_ACCOUNT, &"k".repeat(SECRET_MAX_CHARS + 1))
                .unwrap_err()
                .code,
            ErrorCode::InvalidInput
        );
        assert!(store.read(LLM_ACCOUNT).unwrap().is_none());
    }
}
