//! Shared application state.
//!
//! One `AppState` owns everything the commands need: the coordinator, the
//! SQLite pool, the model store, the STT provider and the persisted settings.
//! Passing a single handle keeps the command signatures honest about the fact
//! that all of this is one process with one lifecycle.

use crate::error::{AppError, AppResult, ErrorCode};
use crate::model_store::ModelStore;
use crate::observability::EventLog;
use crate::providers::secrets::SecretStore;
use crate::providers::stt::WhisperCliProvider;
use crate::providers::tts::{TtsProvider, UnavailableTts};
use crate::quick_flow::QuickFlowCoordinator;
use crate::settings::LlmSettings;
use crate::storage::StorageRoot;
use crate::text_insertion::InsertionCoordinator;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

/// Five minutes, visible during recording and enforced by the capture thread.
pub const MAX_CAPTURE: Duration = Duration::from_secs(300);

/// `Ctrl+Shift+*` belongs to AIOSON Capture on this owner's machine — its
/// launcher is `Ctrl+Shift+Space`, the exact combination this app used to
/// claim, and screenshot/recording take `Ctrl+Shift+4`/`Ctrl+Shift+5`. Two
/// resident apps racing for one accelerator means whichever registers first
/// wins and the other silently does nothing, so AudioText moved to the
/// `Ctrl+Alt+*` family: G for gravar, E for explicar (owner decision,
/// 2026-08-10). Both stay remappable and the tray stays the recovery path.
pub const DEFAULT_CAPTURE_HOTKEY: &str = "Ctrl+Alt+G";
pub const DEFAULT_EXPLAIN_HOTKEY: &str = "Ctrl+Alt+E";

/// How the window is painted. `System` follows Windows; the other two pin it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub capture_hotkey: String,
    pub explain_hotkey: String,
    pub microphone_name: Option<String>,
    /// `default` so a `settings.json` written before the theme existed keeps
    /// the hotkeys the user configured instead of being rejected as malformed
    /// and silently reset.
    #[serde(default)]
    pub theme: Theme,
    /// Where `Explicar clipboard` sends text, and whether that was authorised.
    /// Same reasoning as `theme`: a file written before this field existed must
    /// keep its accelerators.
    #[serde(default)]
    pub llm: LlmSettings,
}

// The transcription language is not a setting here: it belongs to the pinned
// provider manifest (`selection.language`), which is what `whisper-cli` is
// actually invoked with. A second, unread field claiming to control it would be
// a promise the app does not keep.

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            capture_hotkey: DEFAULT_CAPTURE_HOTKEY.to_string(),
            explain_hotkey: DEFAULT_EXPLAIN_HOTKEY.to_string(),
            microphone_name: None,
            theme: Theme::default(),
            llm: LlmSettings::default(),
        }
    }
}

impl AppSettings {
    /// Rejects an accelerator the app cannot honour before anything is written.
    /// The two gestures must stay distinct, otherwise one silently shadows the
    /// other (AC-AAT-standalone-03).
    pub fn validate(&self) -> AppResult<()> {
        for accelerator in [&self.capture_hotkey, &self.explain_hotkey] {
            // Counted in characters: the UI caps the field at 64 characters, and
            // a byte limit would reject a shorter accelerator typed with
            // multi-byte input.
            if accelerator.trim().is_empty() || accelerator.chars().count() > 64 {
                return Err(AppError::with_message(
                    ErrorCode::InvalidInput,
                    "O atalho informado não é válido.",
                ));
            }
        }
        if self
            .capture_hotkey
            .eq_ignore_ascii_case(&self.explain_hotkey)
        {
            return Err(AppError::with_message(
                ErrorCode::InvalidInput,
                "Os dois atalhos precisam ser combinações diferentes.",
            ));
        }
        Ok(())
    }

    pub fn load(path: &std::path::Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(settings) if settings.validate().is_ok() => settings,
            _ => {
                tracing::warn!(target: "settings", "settings file unusable; falling back to defaults");
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &std::path::Path) -> AppResult<()> {
        let staging = path.with_extension("json.part");
        let encoded = serde_json::to_vec_pretty(self).map_err(|error| {
            tracing::error!(target: "settings", error = %error, "settings could not be encoded");
            AppError::new(ErrorCode::Internal)
        })?;
        std::fs::write(&staging, encoded)?;
        std::fs::rename(&staging, path)?;
        Ok(())
    }
}

/// Result of trying to register one accelerator with the OS.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyRegistration {
    pub accelerator: String,
    pub registered: bool,
    pub conflict_reason: Option<String>,
}

pub struct AppState {
    pub flow: Mutex<QuickFlowCoordinator>,
    pub pool: SqlitePool,
    pub storage: StorageRoot,
    pub models: Arc<ModelStore>,
    pub stt: WhisperCliProvider,
    /// The speech boundary. `UnavailableTts` until the pt-BR gate passes, which
    /// is a state of the product rather than a placeholder for one
    /// (PROM-011, AC-AAT-speak-03).
    pub tts: Arc<dyn TtsProvider>,
    /// The API key store. Behind a trait so the boundary tests can drive the
    /// explain flow without touching the machine's real credential store.
    pub secrets: Arc<dyn SecretStore>,
    pub settings: Mutex<AppSettings>,
    pub hotkeys: Mutex<Vec<HotkeyRegistration>>,
    /// Ephemeral native target for the active capture. It is never serialized,
    /// logged, backed up or projected to the webview.
    pub insertion: InsertionCoordinator,
    /// Allowlisted local events. Never carries content (AC-AAT-data-02).
    pub events: EventLog,
    /// Last failure per provider id, kept until it succeeds again. Settings
    /// shows it, which is why it survives the call that produced it
    /// (AC-AAT-providers-01).
    pub provider_errors: Mutex<HashMap<String, String>>,
    settings_path: PathBuf,
}

impl AppState {
    pub fn new(
        pool: SqlitePool,
        storage: StorageRoot,
        models: Arc<ModelStore>,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        let settings_path = storage.path().join("settings.json");
        let settings = AppSettings::load(&settings_path);
        let stt = WhisperCliProvider::new(Arc::clone(&models), storage.temp_audio_dir());
        let events = EventLog::new(&storage.logs_dir());

        Self {
            flow: Mutex::new(QuickFlowCoordinator::new(MAX_CAPTURE)),
            pool,
            storage,
            models,
            stt,
            tts: Arc::new(UnavailableTts::with_reason(
                "A voz pt-BR ainda não passou pelo gate de qualidade e por isso não está instalada. A explicação continua disponível para copiar e salvar.",
            )),
            secrets,
            settings: Mutex::new(settings),
            hotkeys: Mutex::new(Vec::new()),
            insertion: InsertionCoordinator::default(),
            events,
            provider_errors: Mutex::new(HashMap::new()),
            settings_path,
        }
    }

    pub fn settings_path(&self) -> &std::path::Path {
        &self.settings_path
    }

    /// Path for the temporary WAV of one capture. Named by job, inside the
    /// managed directory, never derived from user text.
    pub fn temp_wav_path(&self) -> PathBuf {
        self.storage
            .temp_audio_dir()
            .join(format!("capture-{}.wav", uuid::Uuid::new_v4()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_distinct_and_valid() {
        let settings = AppSettings::default();
        settings.validate().unwrap();
        assert_ne!(settings.capture_hotkey, settings.explain_hotkey);
    }

    #[test]
    fn identical_accelerators_are_refused() {
        let settings = AppSettings {
            capture_hotkey: "Ctrl+Alt+E".into(),
            explain_hotkey: "ctrl+alt+e".into(),
            ..AppSettings::default()
        };
        assert_eq!(
            settings.validate().unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn empty_accelerator_is_refused() {
        let settings = AppSettings {
            capture_hotkey: "   ".into(),
            ..AppSettings::default()
        };
        assert_eq!(
            settings.validate().unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn unreadable_settings_fall_back_to_defaults_instead_of_failing_startup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"{ not json").unwrap();
        let settings = AppSettings::load(&path);
        assert_eq!(settings.capture_hotkey, DEFAULT_CAPTURE_HOTKEY);
    }

    #[test]
    fn settings_round_trip_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = AppSettings {
            capture_hotkey: "Ctrl+Shift+K".into(),
            ..AppSettings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(AppSettings::load(&path).capture_hotkey, "Ctrl+Shift+K");
    }

    /// The defaults must not collide with AIOSON Capture, which owns
    /// `Ctrl+Shift+Space`, `Ctrl+Shift+4` and `Ctrl+Shift+5` on this machine.
    #[test]
    fn defaults_avoid_the_capture_app_accelerators() {
        let settings = AppSettings::default();
        for taken in ["Ctrl+Shift+Space", "Ctrl+Shift+4", "Ctrl+Shift+5"] {
            assert!(!settings.capture_hotkey.eq_ignore_ascii_case(taken));
            assert!(!settings.explain_hotkey.eq_ignore_ascii_case(taken));
        }
    }

    #[test]
    fn theme_round_trips_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = AppSettings {
            theme: Theme::Dark,
            ..AppSettings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(AppSettings::load(&path).theme, Theme::Dark);
    }

    /// The destination and its consent survive a restart, which is the whole
    /// point of persisting them rather than holding them in the window.
    #[test]
    fn the_llm_destination_and_its_consent_round_trip_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");

        let mut llm = LlmSettings {
            provider_label: "Local".into(),
            endpoint: "http://127.0.0.1:11434/v1/chat/completions".into(),
            model: "llama3".into(),
            ..LlmSettings::default()
        };
        llm.grant_consent(true);

        AppSettings {
            llm: llm.clone(),
            ..AppSettings::default()
        }
        .save(&path)
        .unwrap();

        let loaded = AppSettings::load(&path);
        assert_eq!(loaded.llm, llm);
        assert!(loaded.llm.trusted());
    }

    /// The key must never be in the settings file. This is the assertion that
    /// would fail the day someone "simplifies" the credential store away.
    #[test]
    fn the_settings_file_never_contains_a_secret_shaped_field() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        AppSettings::default().save(&path).unwrap();

        let raw = std::fs::read_to_string(&path).unwrap().to_lowercase();
        for forbidden in ["apikey", "api_key", "secret", "token", "password"] {
            assert!(
                !raw.contains(forbidden),
                "settings.json mencionou {forbidden}"
            );
        }
    }

    /// A settings file written before the theme existed must keep the hotkeys
    /// the user configured; only the missing field falls back.
    #[test]
    fn settings_without_theme_keep_the_configured_hotkeys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            br#"{"captureHotkey":"Ctrl+Alt+K","explainHotkey":"Ctrl+Alt+E","microphoneName":null}"#,
        )
        .unwrap();
        let settings = AppSettings::load(&path);
        assert_eq!(settings.capture_hotkey, "Ctrl+Alt+K");
        assert_eq!(settings.theme, Theme::System);
    }
}
