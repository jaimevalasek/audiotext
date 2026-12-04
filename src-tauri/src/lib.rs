//! AIOSON AudioText — application core.
//!
//! Standalone Windows desktop app. It does not depend on AIOSON Play: there is
//! no `PORT`, no web API, no auth SDK and no ProductBridge. `manifest.json` in
//! the repository root is IDE metadata only.

pub mod audio_capture;
pub mod audio_import;
pub mod desktop;
pub mod error;
pub mod explain;
pub mod model_store;
pub mod observability;
pub mod providers;
pub mod quick_flow;
pub mod settings;
pub mod state;
pub mod storage;
pub mod suggestions;
pub mod text_insertion;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::explain::{ExplainFlow, ExplainOpening};
use crate::model_store::ModelStore;
use crate::observability::{Event, EventKind};
use crate::providers::llm::OpenAiCompatibleClient;
use crate::providers::secrets::{KeyringStore, SecretStore, LLM_ACCOUNT};
use crate::providers::SttProvider;
use crate::quick_flow::{GestureOutcome, QuickFlowSnapshot};
use crate::settings::LlmSettings;
use crate::state::{AppSettings, AppState, HotkeyRegistration, Theme, MAX_CAPTURE};
use crate::storage::{audio, backup, library, search, StorageRoot};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

const EVENT_FLOW_STATE: &str = "quick-flow://state";
const EVENT_CAPTURE_LEVEL: &str = "capture://level";
/// A user-visible sentence raised by a gesture that did not come from the
/// window — a tray item or a global accelerator has no return value to show.
pub const EVENT_NOTICE: &str = "notice://message";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderStatus {
    id: &'static str,
    label: &'static str,
    readiness: &'static str,
    detail: String,
}

/// The local preferences the window renders.
///
/// Deliberately not `AppSettings` itself: that struct also carries the LLM
/// destination and its consent fingerprint, which the UI has no business
/// reading. What the UI needs about the external boundary comes through
/// `LlmStatus`, already reduced to the questions it actually asks.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsProjection {
    capture_hotkey: String,
    explain_hotkey: String,
    microphone_name: Option<String>,
    theme: Theme,
}

impl From<&AppSettings> for SettingsProjection {
    fn from(settings: &AppSettings) -> Self {
        Self {
            capture_hotkey: settings.capture_hotkey.clone(),
            explain_hotkey: settings.explain_hotkey.clone(),
            microphone_name: settings.microphone_name.clone(),
            theme: settings.theme,
        }
    }
}

/// Everything the UI may know about the external boundary. The key is
/// represented by a single boolean and never by its value.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LlmStatus {
    provider_label: String,
    endpoint: String,
    model: String,
    /// Endpoint and model present and accepted by the URL policy.
    configured: bool,
    /// A key exists in the Windows Credential Manager.
    has_key: bool,
    /// Consent granted for exactly this destination, and still valid.
    consent_granted: bool,
    /// Already reduced to "and the destination has not changed".
    trusted_mode: bool,
    /// Host and model, in words.
    destination: String,
}

impl LlmStatus {
    fn build(settings: &LlmSettings, has_key: bool) -> Self {
        Self {
            provider_label: settings.provider_label.clone(),
            endpoint: settings.endpoint.clone(),
            model: settings.model.clone(),
            configured: settings.is_configured() && settings.validate().is_ok(),
            has_key,
            consent_granted: settings.consent_granted(),
            trusted_mode: settings.trusted(),
            destination: settings.destination(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppSnapshot {
    settings: SettingsProjection,
    llm: LlmStatus,
    providers: Vec<ProviderStatus>,
    hotkeys: Vec<HotkeyRegistration>,
    quick_flow: QuickFlowSnapshot,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCaptureRequest {
    final_text: String,
    keep_audio: bool,
    copy_to_clipboard: bool,
    operation_id: String,
}

/// Manual entry. `title` is optional because the fallback belongs next to the
/// one voice and clipboard already use, in Rust (AC-AAT-library-01).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualIdeaRequest {
    title: Option<String>,
    text: String,
    operation_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOutcome {
    idea_id: String,
    /// False when the same operationId had already been persisted.
    created: bool,
    /// Always false for an explanation: its Save does not touch the clipboard.
    clipboard_updated: bool,
}

/// `Clone` is required by `Emitter::emit`, which may fan the payload out to
/// more than one webview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LevelEvent {
    elapsed_ms: u64,
    level: f32,
}

fn broadcast(app: &AppHandle, snapshot: &QuickFlowSnapshot) {
    if desktop::broadcast_dictation(app, snapshot) {
        return;
    }
    if let Err(error) = app.emit(EVENT_FLOW_STATE, snapshot) {
        tracing::warn!(target: "flow", error = %error, "state broadcast failed");
    }
}

fn notify(app: &AppHandle, message: &str) {
    if let Err(error) = app.emit(EVENT_NOTICE, message.to_string()) {
        tracing::warn!(target: "flow", error = %error, "notice could not be delivered");
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command]
async fn app_snapshot(state: State<'_, AppState>) -> AppResult<AppSnapshot> {
    let settings = state.settings.lock().await.clone();
    let hotkeys = state.hotkeys.lock().await.clone();
    let quick_flow = state.flow.lock().await.snapshot();

    let has_key = read_llm_key(&state).is_some();
    let llm = LlmStatus::build(&settings.llm, has_key);

    let stt_ready = state.stt.is_ready();
    let providers = vec![
        ProviderStatus {
            id: "stt",
            label: "Whisper local",
            readiness: if stt_ready { "ready" } else { "not_ready" },
            detail: if stt_ready {
                "Transcrição local pronta. O áudio não sai desta máquina.".to_string()
            } else {
                "O transcritor local ainda não está instalado.".to_string()
            },
        },
        // Three states, not two: an endpoint configured without a key is a real
        // and common situation, and reporting it as "not ready" would send the
        // user back to re-enter a destination that is already correct.
        ProviderStatus {
            id: "llm",
            label: "Linguagem externa",
            readiness: match (llm.configured, llm.has_key) {
                (true, true) => "ready",
                (true, false) => "degraded",
                _ => "not_ready",
            },
            detail: match (llm.configured, llm.has_key) {
                (true, true) => format!("Destino: {}. Só envia quando você pede.", llm.destination),
                (true, false) => "Destino configurado, mas nenhuma chave foi salva.".to_string(),
                _ => "Nenhum endpoint de linguagem configurado.".to_string(),
            },
        },
        ProviderStatus {
            id: "tts",
            label: "Voz pt-BR",
            readiness: "not_ready",
            detail: "A voz pt-BR depende de um gate de qualidade ainda não executado.".to_string(),
        },
    ];

    Ok(AppSnapshot {
        settings: SettingsProjection::from(&settings),
        llm,
        providers,
        hotkeys,
        quick_flow,
    })
}

/// Reads the stored key, treating a store failure as "no key".
///
/// The distinction matters at the point of sending, where the user gets a real
/// error; for a status projection, a Credential Manager that will not answer and
/// an empty one lead to the same sentence and the same next step.
fn read_llm_key(state: &AppState) -> Option<String> {
    match state.secrets.read(LLM_ACCOUNT) {
        Ok(key) => key,
        Err(error) => {
            tracing::warn!(target: "secrets", code = ?error.code, "credential store did not answer");
            None
        }
    }
}

#[tauri::command]
async fn library_get(state: State<'_, AppState>, id: String) -> AppResult<library::IdeaDetail> {
    library::get_idea(&state.pool, &id).await
}

/// Manual entry — the third way into the library (AC-AAT-library-01).
#[tauri::command]
async fn library_create_manual(
    state: State<'_, AppState>,
    request: ManualIdeaRequest,
) -> AppResult<SaveOutcome> {
    let outcome = library::create_manual_idea(
        &state.pool,
        library::NewManualIdea {
            title: request.title.as_deref(),
            text: &request.text,
            operation_id: &request.operation_id,
        },
    )
    .await?;

    Ok(SaveOutcome {
        idea_id: outcome.idea_id,
        created: outcome.created,
        clipboard_updated: false,
    })
}

/// Edits title and final text. Returns the row as it now stands, so the window
/// renders what was written rather than what it sent (AC-AAT-library-02).
#[tauri::command]
async fn library_update(
    state: State<'_, AppState>,
    id: String,
    title: String,
    final_text: String,
) -> AppResult<library::IdeaDetail> {
    library::update_idea(&state.pool, &id, &title, &final_text).await?;
    library::get_idea(&state.pool, &id).await
}

/// Archive, trash and restore. One command for the three moves because they are
/// one rule: the transition table in `library::set_status` decides, not the UI
/// (AC-AAT-library-03).
#[tauri::command]
async fn library_set_status(
    state: State<'_, AppState>,
    id: String,
    status: library::IdeaStatus,
) -> AppResult<library::IdeaDetail> {
    library::set_status(&state.pool, &id, status).await?;
    library::get_idea(&state.pool, &id).await
}

/// Permanent deletion. The window confirms first; this is the point of no
/// return, and it proves the audio is gone before it removes the row.
#[tauri::command]
async fn library_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    library::delete_permanently(&state.pool, &id, &state.storage.kept_audio_dir()).await
}

/// Copies an idea's final text (AC-AAT-library-02).
///
/// The clipboard stays in Rust for the same reason it does in the two quick
/// flows: the window never gets to write it directly. Copy here means the text
/// the user works with, never the raw transcript — that one is the record.
#[tauri::command]
async fn library_copy(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    let idea = library::get_idea(&state.pool, &id).await?;
    app.clipboard()
        .write_text(idea.final_text)
        .map_err(|error| {
            tracing::warn!(target: "clipboard", error = %error, "clipboard write failed");
            AppError::new(ErrorCode::ClipboardFailed)
        })?;
    Ok(())
}

// ---------------------------------------------------------------------------
// CAP-AAT-organize — search, collections, tags and suggestions
// ---------------------------------------------------------------------------

/// Everything the filter controls need to render themselves.
///
/// One call rather than two: the collection list and the tag list are always
/// drawn together, and fetching them separately would let the window show a tag
/// that the collection list already knows is gone.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LibraryFacets {
    collections: Vec<library::CollectionSummary>,
    tags: Vec<library::TagSummary>,
}

/// The list, narrowed by any combination of filters (AC-AAT-organize-01).
///
/// `filter` arrives as one object because the filters combine: passing them as
/// separate arguments would make "which ones are set" a question the window
/// answers, and the empty-slice recovery depends on Rust knowing the answer.
#[tauri::command]
async fn library_search(
    state: State<'_, AppState>,
    filter: search::IdeaFilter,
) -> AppResult<Vec<library::IdeaSummary>> {
    search::list_filtered(&state.pool, &filter).await
}

#[tauri::command]
async fn library_facets(state: State<'_, AppState>) -> AppResult<LibraryFacets> {
    Ok(LibraryFacets {
        collections: library::list_collections(&state.pool).await?,
        tags: library::list_tags(&state.pool).await?,
    })
}

#[tauri::command]
async fn collection_create(
    state: State<'_, AppState>,
    name: String,
) -> AppResult<library::CollectionSummary> {
    library::create_collection(&state.pool, &name).await
}

#[tauri::command]
async fn collection_rename(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> AppResult<library::CollectionSummary> {
    library::rename_collection(&state.pool, &id, &name).await
}

/// Archive and restore. Ideas are untouched by design (AC-AAT-organize-02).
#[tauri::command]
async fn collection_set_status(
    state: State<'_, AppState>,
    id: String,
    status: library::CollectionStatus,
) -> AppResult<library::CollectionSummary> {
    library::set_collection_status(&state.pool, &id, status).await
}

/// Files an idea under a collection, or takes it out of the one it is in.
#[tauri::command]
async fn library_set_collection(
    state: State<'_, AppState>,
    id: String,
    collection_id: Option<String>,
) -> AppResult<library::IdeaDetail> {
    library::assign_collection(&state.pool, &id, collection_id.as_deref()).await?;
    library::get_idea(&state.pool, &id).await
}

/// Replaces the idea's tag set (AC-AAT-organize-03).
#[tauri::command]
async fn library_set_tags(
    state: State<'_, AppState>,
    id: String,
    tags: Vec<String>,
) -> AppResult<library::IdeaDetail> {
    library::set_idea_tags(&state.pool, &id, &tags).await?;
    library::get_idea(&state.pool, &id).await
}

/// Asks the configured model how this idea could be organised
/// (AC-AAT-organize-04).
///
/// Nothing is written here. The command returns a proposal and the window
/// applies it, field by field, through the same commands the user would have
/// used by hand — which is what makes rejecting free and accepting visible.
///
/// It is an external send, so it obeys the explain boundary's consent rule: a
/// destination the user has never authorised is refused here rather than being
/// quietly sent to because this button happens to live somewhere else
/// (AC-AAT-explain-02).
#[tauri::command]
async fn library_suggest_organisation(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<suggestions::OrganisationSuggestion> {
    let llm = { state.settings.lock().await.llm.clone() };
    if !llm.is_configured() {
        return Err(AppError::new(ErrorCode::LlmNotConfigured));
    }
    llm.validate()?;
    if !llm.consent_granted() {
        return Err(AppError::with_message(
            ErrorCode::ConsentRequired,
            "Este destino ainda não foi autorizado. Use Explicar clipboard uma vez para autorizá-lo antes de pedir sugestões.",
        ));
    }

    let key = read_llm_key(&state).ok_or_else(|| AppError::new(ErrorCode::LlmKeyMissing))?;
    let idea = library::get_idea(&state.pool, &id).await?;

    let existing = library::list_collections(&state.pool)
        .await?
        .into_iter()
        .filter(|collection| collection.status == library::CollectionStatus::Active)
        .map(|collection| collection.name)
        .collect::<Vec<_>>();

    let client = OpenAiCompatibleClient::new(&llm.endpoint, &llm.model, &key)?;
    let body = suggestions::build_request_body(
        client.model(),
        &suggestions::SuggestionInput {
            title: &idea.title,
            text: &idea.final_text,
            existing_collections: &existing,
        },
    );

    let answer = client.complete(body).await?;
    suggestions::parse_suggestion(&answer, &existing)
}

// ---------------------------------------------------------------------------
// CAP-AAT-data — kept audio, export, restore and the local log
// ---------------------------------------------------------------------------

/// Reads the kept recording of a voice idea for playback (AC-AAT-data-06).
///
/// The bytes travel as a raw IPC response rather than as JSON: a five-minute
/// WAV encoded as an array of numbers would be an order of magnitude larger
/// than the file. The window gets audio for one idea it asked for — not a
/// filesystem capability, which is why there is still no path in the answer.
///
/// A file that is no longer there clears the column on the way out: a row that
/// goes on claiming an audio which does not exist is the one inconsistency the
/// "file first, row second" removal ordering can leave behind, and this is where
/// it becomes visible.
#[tauri::command]
async fn library_audio(state: State<'_, AppState>, id: String) -> AppResult<tauri::ipc::Response> {
    let Some(filename) = library::kept_audio_filename(&state.pool, &id).await? else {
        return Err(AppError::with_message(
            ErrorCode::NotFound,
            "Esta ideia não tem áudio mantido.",
        ));
    };

    // The `audio_played` budget is measured from this duration, and the event
    // used to carry only a byte count — so the benchmark filtered on
    // `duration_ms` and found nothing, and the 3-second gate reported "sem
    // amostras" no matter how much the app was used.
    //
    // What this covers is the read, which is the part of "Play to first audio"
    // the core can see; decoding and starting playback happen in the window,
    // after this returns. It is a floor for that budget rather than the whole
    // of it, and a floor that can actually collect samples beats a gate that
    // never fires.
    let started = std::time::Instant::now();

    match audio::read_kept(&state.storage.kept_audio_dir(), &filename) {
        Ok(bytes) => {
            state.events.record(
                Event::ok(EventKind::AudioPlayed)
                    .with_duration(started.elapsed().as_millis() as u64)
                    .with_bytes(bytes.len() as u64),
            );
            Ok(tauri::ipc::Response::new(bytes))
        }
        Err(error) => {
            if error.code == ErrorCode::NotFound {
                library::clear_audio_filename(&state.pool, &id).await?;
            }
            state
                .events
                .record(Event::failed(EventKind::AudioPlayed, error.code));
            Err(error)
        }
    }
}

/// Drops the kept recording without touching the text (AC-AAT-data-01).
#[tauri::command]
async fn library_remove_audio(
    state: State<'_, AppState>,
    id: String,
) -> AppResult<library::IdeaDetail> {
    match library::remove_kept_audio(&state.pool, &id, &state.storage.kept_audio_dir()).await {
        Ok(()) => state.events.record(Event::ok(EventKind::AudioRemoved)),
        Err(error) => {
            state
                .events
                .record(Event::failed(EventKind::AudioRemoved, error.code));
            return Err(error);
        }
    }
    library::get_idea(&state.pool, &id).await
}

/// Writes a readable package of the whole library (AC-AAT-data-03).
#[tauri::command]
async fn data_export(state: State<'_, AppState>) -> AppResult<backup::ExportOutcome> {
    let outcome = backup::export(&state.pool, &state.storage).await;
    match &outcome {
        Ok(export) => state.events.record(
            Event::ok(EventKind::ExportCompleted)
                .with_items(export.counts.ideas as u64)
                .with_bytes(export.bytes),
        ),
        Err(error) => state
            .events
            .record(Event::failed(EventKind::ExportCompleted, error.code)),
    }
    outcome
}

/// Applies a package (AC-AAT-data-04).
///
/// The path is typed by the user because the V1 has no file dialog. It is
/// treated as untrusted input all the same: the package is validated whole
/// before a single row is written, and nothing lands outside the managed audio
/// directory.
#[tauri::command]
async fn data_restore(
    state: State<'_, AppState>,
    path: String,
) -> AppResult<backup::RestoreOutcome> {
    if path.trim().is_empty() {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Informe o caminho do arquivo .zip do backup.",
        ));
    }

    let outcome = backup::restore(
        &state.pool,
        &state.storage,
        std::path::Path::new(path.trim()),
    )
    .await;
    match &outcome {
        Ok(restore) => state
            .events
            .record(Event::ok(EventKind::RestoreCompleted).with_items(restore.ideas_added as u64)),
        Err(error) => state
            .events
            .record(Event::refused(EventKind::RestoreCompleted, error.code)),
    }
    outcome
}

/// Where exported packages land, so the window can show it.
#[tauri::command]
async fn data_exports_dir(state: State<'_, AppState>) -> AppResult<String> {
    Ok(state.storage.exports_dir().to_string_lossy().to_string())
}

/// The last recorded events, verbatim.
///
/// Showing the log inside the app is what turns "nothing you write is recorded"
/// from a claim into something the user can check for themselves
/// (AC-AAT-data-02).
#[tauri::command]
async fn data_log_tail(state: State<'_, AppState>, limit: usize) -> AppResult<Vec<String>> {
    Ok(state.events.tail(limit.min(200)))
}

/// Copies a path the app itself produced. The clipboard stays in Rust, as
/// everywhere else; the argument is checked against the one directory this
/// command is allowed to name.
#[tauri::command]
async fn data_copy_path(app: AppHandle, state: State<'_, AppState>, path: String) -> AppResult<()> {
    let exports = state.storage.exports_dir();
    if !std::path::Path::new(&path).starts_with(&exports) {
        return Err(AppError::new(ErrorCode::InvalidInput));
    }
    app.clipboard().write_text(path).map_err(|error| {
        tracing::warn!(target: "clipboard", error = %error, "clipboard write failed");
        AppError::new(ErrorCode::ClipboardFailed)
    })
}

// ---------------------------------------------------------------------------
// CAP-AAT-providers — status, credentials and managed assets
// ---------------------------------------------------------------------------

/// The fixed text a provider test sends (AC-AAT-providers-01).
///
/// A constant, shown in Settings before the button is pressed. Testing with the
/// clipboard or with something from the library would make "check the provider"
/// a way to send the user's own words somewhere without a preview.
pub const LLM_TEST_SAMPLE: &str =
    "Este é um teste fixo do AudioText. Responda com uma frase curta confirmando que recebeu este texto.";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ManagedAsset {
    id: String,
    label: String,
    state: crate::model_store::AssetState,
    /// What the manifest says it weighs, shown before consent.
    declared_bytes: u64,
    /// What it weighs here right now. Zero when it is not installed.
    local_bytes: u64,
    license: String,
    origin: String,
}

/// Everything Settings shows for one provider (AC-AAT-providers-01).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderDetail {
    id: &'static str,
    label: String,
    readiness: &'static str,
    detail: String,
    /// Where it runs or where it sends. Never a URL with a token in it.
    destination: String,
    language: String,
    /// Model or voice in use, in words.
    model: String,
    local_bytes: u64,
    /// The last failure this provider reported, kept until it succeeds again.
    last_error: Option<String>,
    assets: Vec<ManagedAsset>,
    /// The exact text a test would send. Empty when the test is local.
    test_sample: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProviderTestResult {
    ok: bool,
    message: String,
    /// What was actually sent, so the result can be read against it.
    sample: String,
}

/// Progress of a managed download. Emitted while Install or Repair runs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AssetProgress {
    asset_id: String,
    received_bytes: u64,
    declared_bytes: u64,
}

pub const EVENT_ASSET_PROGRESS: &str = "models://progress";

async fn record_provider_error(state: &AppState, provider: &str, message: Option<String>) {
    let mut errors = state.provider_errors.lock().await;
    match message {
        Some(message) => {
            errors.insert(provider.to_string(), message);
        }
        None => {
            errors.remove(provider);
        }
    }
}

#[tauri::command]
async fn providers_detail(state: State<'_, AppState>) -> AppResult<Vec<ProviderDetail>> {
    let settings = state.settings.lock().await.clone();
    let errors = state.provider_errors.lock().await.clone();
    let llm = LlmStatus::build(&settings.llm, read_llm_key(&state).is_some());

    let assets: Vec<ManagedAsset> = state
        .models
        .status()
        .into_iter()
        .map(|status| ManagedAsset {
            local_bytes: state.models.installed_bytes(&status.id),
            origin: state.models.origin_of(&status.id),
            id: status.id,
            label: status.label,
            state: status.state,
            declared_bytes: status.size_bytes,
            license: status.license,
        })
        .collect();

    let stt_ready = state.stt.is_ready();
    let stt_bytes = assets.iter().map(|asset| asset.local_bytes).sum();

    Ok(vec![
        ProviderDetail {
            id: "stt",
            label: "Transcrição local (Whisper)".to_string(),
            readiness: if stt_ready { "ready" } else { "not_ready" },
            detail: if stt_ready {
                "Pronto. O áudio é transcrito nesta máquina e não sai dela.".to_string()
            } else {
                "Instale o transcritor e o modelo para capturar por voz. Até lá, a biblioteca e a explicação de texto continuam funcionando.".to_string()
            },
            destination: "Nesta máquina".to_string(),
            language: state.models.language().to_string(),
            model: state
                .models
                .active_model()
                .map(|model| model.label.clone())
                .unwrap_or_else(|| "nenhum modelo no manifesto".to_string()),
            local_bytes: stt_bytes,
            last_error: errors.get("stt").cloned(),
            assets,
            test_sample: String::new(),
        },
        ProviderDetail {
            id: "llm",
            label: "Linguagem externa".to_string(),
            readiness: match (llm.configured, llm.has_key) {
                (true, true) => "ready",
                (true, false) => "degraded",
                _ => "not_ready",
            },
            detail: match (llm.configured, llm.has_key) {
                (true, true) => "Configurado. Só envia quando você pede.".to_string(),
                (true, false) => "Destino configurado, mas nenhuma chave foi salva.".to_string(),
                _ => "Nenhum endpoint configurado. Nada é enviado para fora daqui.".to_string(),
            },
            destination: llm.destination.clone(),
            language: "português do Brasil".to_string(),
            model: settings.llm.model.clone(),
            local_bytes: 0,
            last_error: errors.get("llm").cloned(),
            assets: Vec::new(),
            test_sample: LLM_TEST_SAMPLE.to_string(),
        },
        ProviderDetail {
            id: "tts",
            label: "Voz pt-BR".to_string(),
            readiness: if state.tts.is_ready() {
                "ready"
            } else {
                "not_ready"
            },
            detail: if state.tts.is_ready() {
                "Pronto. A síntese acontece nesta máquina.".to_string()
            } else {
                "A voz pt-BR depende de um gate de qualidade que ainda não foi executado. Copiar e salvar a explicação continuam funcionando.".to_string()
            },
            destination: "Nesta máquina".to_string(),
            language: "pt-BR".to_string(),
            model: state.tts.voice(),
            local_bytes: 0,
            last_error: errors.get("tts").cloned(),
            assets: Vec::new(),
            test_sample: String::new(),
        },
    ])
}

/// Install and Repair. `consent` must be an explicit decision taken after seeing
/// the size and the origin (AC-AAT-providers-03).
#[tauri::command]
async fn provider_install(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_id: String,
    consent: bool,
    repair: bool,
) -> AppResult<()> {
    let models = Arc::clone(&state.models);
    let handle = app.clone();
    let progress_id = asset_id.clone();

    // Emitted straight from the download loop. The payload is three numbers and
    // an id — no path, no origin, nothing about the user.
    let sink: Box<crate::model_store::ProgressSink> =
        Box::new(move |received: u64, declared: u64| {
            let _ = handle.emit(
                EVENT_ASSET_PROGRESS,
                AssetProgress {
                    asset_id: progress_id.clone(),
                    received_bytes: received,
                    declared_bytes: declared,
                },
            );
        });

    let outcome = if repair {
        models.repair_asset(&asset_id, consent, &sink).await
    } else {
        models.install_asset(&asset_id, consent, &sink).await
    };

    match &outcome {
        Ok(()) => {
            record_provider_error(&state, "stt", None).await;
            state.events.record(Event::ok(EventKind::ModelInstall));
        }
        Err(error) => {
            record_provider_error(&state, "stt", Some(error.message.clone())).await;
            state
                .events
                .record(Event::failed(EventKind::ModelInstall, error.code));
        }
    }
    outcome
}

#[tauri::command]
async fn provider_verify(
    state: State<'_, AppState>,
    asset_id: String,
) -> AppResult<crate::model_store::AssetState> {
    state.models.verify_asset(&asset_id)
}

#[tauri::command]
async fn provider_remove(state: State<'_, AppState>, asset_id: String) -> AppResult<()> {
    state.models.remove(&asset_id)
}

/// Checks a provider with a fixed sample (AC-AAT-providers-01).
#[tauri::command]
async fn provider_test(
    state: State<'_, AppState>,
    provider: String,
) -> AppResult<ProviderTestResult> {
    match provider.as_str() {
        // Local: the honest test is that the pinned bytes are the pinned bytes.
        "stt" => {
            let mut broken = Vec::new();
            for status in state.models.status() {
                if status.state != crate::model_store::AssetState::Installed {
                    broken.push(status.label);
                }
            }
            let ok = broken.is_empty();
            record_provider_error(
                &state,
                "stt",
                (!ok).then(|| format!("Arquivos ausentes ou corrompidos: {}", broken.join(", "))),
            )
            .await;
            Ok(ProviderTestResult {
                ok,
                message: if ok {
                    "Transcritor e modelo conferem com o manifesto publicado.".to_string()
                } else {
                    format!(
                        "Estes arquivos estão ausentes ou corrompidos: {}. Use Reparar.",
                        broken.join(", ")
                    )
                },
                sample: String::new(),
            })
        }
        "llm" => {
            let llm = { state.settings.lock().await.llm.clone() };
            if !llm.is_configured() {
                return Err(AppError::new(ErrorCode::LlmNotConfigured));
            }
            llm.validate()?;
            let key =
                read_llm_key(&state).ok_or_else(|| AppError::new(ErrorCode::LlmKeyMissing))?;

            let client = OpenAiCompatibleClient::new(&llm.endpoint, &llm.model, &key)?;
            // The fixed sample goes through the same sealed envelope the real
            // flow uses, so a test proves the path the user's text would take.
            match client.explain(LLM_TEST_SAMPLE).await {
                Ok(_) => {
                    record_provider_error(&state, "llm", None).await;
                    Ok(ProviderTestResult {
                        ok: true,
                        message: format!("{} respondeu.", llm.destination()),
                        sample: LLM_TEST_SAMPLE.to_string(),
                    })
                }
                Err(error) => {
                    record_provider_error(&state, "llm", Some(error.message.clone())).await;
                    Ok(ProviderTestResult {
                        ok: false,
                        message: error.message,
                        sample: LLM_TEST_SAMPLE.to_string(),
                    })
                }
            }
        }
        "tts" => Ok(ProviderTestResult {
            ok: false,
            message: "A voz pt-BR ainda não passou pelo gate de qualidade e não está instalada."
                .to_string(),
            sample: String::new(),
        }),
        _ => Err(AppError::new(ErrorCode::NotFound)),
    }
}

// ---------------------------------------------------------------------------
// CAP-AAT-speak
// ---------------------------------------------------------------------------

/// What speaking a text would involve (AC-AAT-speak-02).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SpeechPlan {
    segments: Vec<crate::providers::tts::SpeechSegment>,
    voice: String,
}

/// Prepares the explanation for playback.
///
/// Segmentation runs first and is reported even when the provider is not ready:
/// the window can then say what it *would* speak, which is the difference
/// between a feature that is unavailable and one that is broken. With no
/// approved voice installed this returns `tts_not_ready`, and the caller keeps
/// Copy and Save exactly as they were (AC-AAT-speak-04).
#[tauri::command]
async fn speak_prepare(state: State<'_, AppState>, text: String) -> AppResult<SpeechPlan> {
    let segments = crate::providers::tts::segment_text(&text)?;
    if !state.tts.is_ready() {
        // The synthesis call is what carries the actionable reason, so the
        // refusal comes from the provider rather than from a second message
        // written here that could drift away from it.
        return Err(state
            .tts
            .synthesise(&segments[0])
            .err()
            .unwrap_or_else(|| AppError::new(ErrorCode::TtsNotReady)));
    }
    Ok(SpeechPlan {
        segments,
        voice: state.tts.voice(),
    })
}

#[tauri::command]
async fn focus_main_window(app: AppHandle) -> AppResult<()> {
    desktop::focus_main_window(&app);
    Ok(())
}

#[tauri::command]
async fn settings_update_hotkeys(
    app: AppHandle,
    state: State<'_, AppState>,
    capture_hotkey: String,
    explain_hotkey: String,
) -> AppResult<Vec<HotkeyRegistration>> {
    let mut settings = state.settings.lock().await;
    let candidate = AppSettings {
        capture_hotkey,
        explain_hotkey,
        ..settings.clone()
    };
    candidate.validate()?;

    // Register first: an accelerator the OS refuses must not be persisted as if
    // it worked, but a refusal is reported rather than rolled back so the tray
    // stays the documented recovery.
    let registrations =
        desktop::register_hotkeys(&app, &candidate.capture_hotkey, &candidate.explain_hotkey);
    candidate.save(state.settings_path())?;
    *settings = candidate;
    *state.hotkeys.lock().await = registrations.clone();
    Ok(registrations)
}

/// Pins the theme, or hands it back to Windows with `System`.
///
/// It goes through the same settings file as the accelerators rather than
/// through webview storage: the preference must survive a reinstall of the
/// webview cache exactly like every other setting, and one store that can
/// disagree with another is worse than no persistence at all.
#[tauri::command]
async fn settings_update_theme(
    state: State<'_, AppState>,
    theme: Theme,
) -> AppResult<SettingsProjection> {
    let mut settings = state.settings.lock().await;
    let candidate = AppSettings {
        theme,
        ..settings.clone()
    };
    candidate.validate()?;
    candidate.save(state.settings_path())?;
    *settings = candidate;
    Ok(SettingsProjection::from(&*settings))
}

// ---------------------------------------------------------------------------
// The external boundary: destination, key, consent
// ---------------------------------------------------------------------------

/// Sets where `Explicar clipboard` sends text.
///
/// Any change to the destination revokes the consent attached to it. That is not
/// a courtesy — an authorisation the user gave for one endpoint must not silently
/// carry over to another (AC-AAT-explain-02). The revocation is implicit in the
/// fingerprint, but it is done explicitly here too so the persisted file never
/// holds a stale `trustedMode: true`.
#[tauri::command]
async fn settings_update_llm(
    state: State<'_, AppState>,
    provider_label: String,
    endpoint: String,
    model: String,
) -> AppResult<LlmStatus> {
    let mut settings = state.settings.lock().await;

    let mut llm = LlmSettings {
        provider_label: provider_label.trim().to_string(),
        endpoint: endpoint.trim().to_string(),
        model: model.trim().to_string(),
        trusted_mode: settings.llm.trusted_mode,
        consent_fingerprint: settings.llm.consent_fingerprint.clone(),
    };
    llm.validate()?;

    if llm.fingerprint() != settings.llm.fingerprint() {
        llm.revoke_consent();
    }

    let candidate = AppSettings {
        llm,
        ..settings.clone()
    };
    candidate.save(state.settings_path())?;
    *settings = candidate;

    Ok(LlmStatus::build(
        &settings.llm,
        read_llm_key(&state).is_some(),
    ))
}

/// Stores the API key in the Windows Credential Manager.
///
/// The key is taken by value and dropped at the end of this function. It is
/// never echoed back, never written to `settings.json`, never logged and never
/// returned in the status — the UI only ever learns `hasKey`.
#[tauri::command]
async fn settings_set_llm_key(state: State<'_, AppState>, key: String) -> AppResult<LlmStatus> {
    state.secrets.store(LLM_ACCOUNT, &key)?;
    let settings = state.settings.lock().await;
    Ok(LlmStatus::build(&settings.llm, true))
}

#[tauri::command]
async fn settings_clear_llm_key(state: State<'_, AppState>) -> AppResult<LlmStatus> {
    state.secrets.delete(LLM_ACCOUNT)?;
    let settings = state.settings.lock().await;
    Ok(LlmStatus::build(&settings.llm, false))
}

/// Turns trusted mode on or off for the destination as it stands now.
///
/// It cannot be enabled from Settings for a destination the user has never
/// authorised: dispensing with the preview is a decision about a specific place
/// the text goes, and it should follow having seen that place at least once,
/// not precede it. Disabling leaves the consent in place — the user asked for
/// the preview back, not to re-authorise from scratch.
#[tauri::command]
async fn settings_set_trusted_mode(
    state: State<'_, AppState>,
    enabled: bool,
) -> AppResult<LlmStatus> {
    let mut settings = state.settings.lock().await;
    settings.llm.validate()?;

    if enabled && !settings.llm.consent_granted() {
        return Err(AppError::with_message(
            ErrorCode::ConsentRequired,
            "Autorize um envio para este destino antes de dispensar a pré-visualização.",
        ));
    }

    let mut llm = settings.llm.clone();
    llm.trusted_mode = enabled;

    let candidate = AppSettings {
        llm,
        ..settings.clone()
    };
    candidate.save(state.settings_path())?;
    *settings = candidate;

    Ok(LlmStatus::build(
        &settings.llm,
        read_llm_key(&state).is_some(),
    ))
}

/// Downloads the pinned sidecar and model. `consent` must be an explicit user
/// decision taken after seeing size and origin.
#[tauri::command]
async fn models_install(state: State<'_, AppState>, consent: bool) -> AppResult<()> {
    state.models.install_runtime(consent).await?;
    state.models.install_active_model(consent).await?;
    Ok(())
}

#[tauri::command]
async fn capture_start(app: AppHandle) -> AppResult<QuickFlowSnapshot> {
    let target = text_insertion::capture_target();
    begin_capture_with_target(app, target).await
}

/// Opens the capture flow.
///
/// This is the single entry point for every gesture — titlebar button, tray
/// item and global accelerator — so none of them can reach a different state
/// machine. The tray and the accelerator call it directly from Rust rather than
/// emitting an event, because a gesture must not depend on the window being
/// mounted and listening (AC-AAT-standalone-02, AC-AAT-standalone-03).
pub async fn begin_capture(app: AppHandle) -> AppResult<QuickFlowSnapshot> {
    let target = text_insertion::capture_target();
    begin_capture_with_target(app, target).await
}

pub(crate) async fn begin_capture_with_target(
    app: AppHandle,
    target: Option<text_insertion::InsertionTarget>,
) -> AppResult<QuickFlowSnapshot> {
    begin_capture_in_mode(app, target, false).await
}

pub(crate) async fn begin_capture_in_mode(
    app: AppHandle,
    target: Option<text_insertion::InsertionTarget>,
    dictation: bool,
) -> AppResult<QuickFlowSnapshot> {
    let state = app.state::<AppState>();

    {
        let mut flow = state.flow.lock().await;
        if let GestureOutcome::AlreadyActive(_) = flow.request_capture() {
            let snapshot = flow.snapshot();
            let busy = snapshot.busy_reason.clone();
            drop(flow);
            if dictation {
                return Err(AppError::with_message(
                    ErrorCode::FlowBusy,
                    "Conclua ou feche a captura aberta no AudioText antes de iniciar outro ditado.",
                ));
            }
            desktop::focus_main_window(&app);
            broadcast(&app, &snapshot);
            if let Some(reason) = busy.as_deref() {
                notify(&app, reason);
            }
            return Ok(snapshot);
        }
        let can_insert = state.insertion.replace(target);
        flow.set_can_insert(can_insert);
        state_for_dictation(&app, dictation);
    }

    if dictation {
        if let Err(error) = desktop::prepare_dictation(&app).await {
            state.flow.lock().await.acquisition_failed();
            return fail_capture(&app, &state, error).await;
        }
    }

    // The coordinator is now claimed. Every exit from here must either enter
    // Recording or release the claim, otherwise the app stays busy forever.
    let level_app = app.clone();
    // `audio_capture::start` waits for the device to open before it returns, and
    // WASAPI can take seconds over that. On a runtime worker that wait blocks
    // every other task on the same thread — including the gesture the user is
    // making right now. It belongs on the blocking pool (AC-AAT-capture-01).
    let handle = tauri::async_runtime::spawn_blocking(move || {
        audio_capture::start(
            MAX_CAPTURE,
            Box::new(move |sample| {
                let _ = level_app.emit(
                    EVENT_CAPTURE_LEVEL,
                    LevelEvent {
                        elapsed_ms: sample.elapsed_ms,
                        level: sample.level,
                    },
                );
            }),
        )
        .map_err(desktop::capture_access_error)
    })
    .await
    .unwrap_or_else(|error| {
        tracing::error!(target: "capture", error = %error, "capture start task failed");
        Err(AppError::new(ErrorCode::Internal))
    });

    let mut flow = state.flow.lock().await;
    let started = match handle {
        Ok(handle) => match flow.recording_started(handle) {
            Ok(()) => true,
            Err(error) => {
                flow.acquisition_failed();
                flow.failed(&error);
                false
            }
        },
        Err(error) => {
            // The device never opened, so there is no buffer to keep.
            flow.acquisition_failed();
            flow.failed(&error);
            false
        }
    };
    let snapshot = flow.snapshot();
    drop(flow);

    if !dictation {
        desktop::focus_main_window(&app);
    }
    broadcast(&app, &snapshot);
    if started {
        // Cloned rather than moved: `state` still borrows `app` in this scope.
        spawn_capture_watchdog(app.clone());
    }
    Ok(snapshot)
}

fn state_for_dictation(app: &AppHandle, active: bool) {
    app.state::<desktop::DictationState>()
        .active
        .store(active, std::sync::atomic::Ordering::Release);
}

/// Transcribes an audio or video file dropped on the main window (simple plan
/// `file-transcription-drop`).
///
/// The path comes from the native drop event, never from the webview: no
/// command accepts a filesystem path from the frontend, so the window still
/// cannot ask Rust to read an arbitrary file. Once decoded, the audio enters
/// the capture flow at Transcribing, and every later step — result, Retry,
/// Save, Keep, Copy, Cancel — is the capture's own.
pub(crate) async fn begin_file_import(app: AppHandle, paths: Vec<std::path::PathBuf>) {
    let mut paths = paths.into_iter();
    let Some(path) = paths.next() else {
        return;
    };
    let ignored = paths.count();

    let state = app.state::<AppState>();
    {
        let mut flow = state.flow.lock().await;
        // Same claim as every capture gesture, so a drop can never start a
        // parallel job beside a recording or an explanation.
        if let GestureOutcome::AlreadyActive(_) = flow.request_capture() {
            let snapshot = flow.snapshot();
            drop(flow);
            broadcast(&app, &snapshot);
            notify(
                &app,
                "Conclua ou feche o fluxo aberto antes de transcrever um arquivo.",
            );
            return;
        }
        // A file has no text field behind it and is never a dictation.
        let can_insert = state.insertion.replace(None);
        flow.set_can_insert(can_insert);
        state_for_dictation(&app, false);
    }

    if ignored > 0 {
        notify(&app, "Um arquivo por vez: transcrevendo só o primeiro.");
    }

    // Decoding half an hour of compressed audio and writing the WAV both block;
    // neither belongs on a runtime worker.
    let wav_path = state.temp_wav_path();
    let target = wav_path.clone();
    let prepared = tauri::async_runtime::spawn_blocking(move || -> AppResult<u64> {
        let audio = audio_import::decode_file(&path, audio_import::MAX_IMPORT_DURATION)?;
        if audio.is_silent() {
            return Err(AppError::with_message(
                ErrorCode::SilentCapture,
                "O arquivo não tem som audível para transcrever.",
            ));
        }
        audio.write_wav(&target)?;
        Ok(audio.duration_ms)
    })
    .await
    .unwrap_or_else(|error| {
        // A decoder panic on a malformed file lands here, not in the process.
        tracing::error!(target: "import", error = %error, "decode task failed");
        Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "Não foi possível ler este arquivo de áudio.",
        ))
    });

    let duration_ms = match prepared {
        Ok(duration_ms) => duration_ms,
        Err(error) => {
            remove_import_wav(&wav_path);
            state.flow.lock().await.acquisition_failed();
            tracing::info!(target: "import", code = ?error.code, "dropped file refused");
            notify(&app, &error.message);
            return;
        }
    };

    {
        let mut flow = state.flow.lock().await;
        if flow.import_started(wav_path.clone(), duration_ms).is_err() {
            // Exit reset the flow while the file was decoding; the user already
            // closed what this job would reopen.
            drop(flow);
            remove_import_wav(&wav_path);
            return;
        }
        let snapshot = flow.snapshot();
        drop(flow);
        desktop::focus_main_window(&app);
        broadcast(&app, &snapshot);
    }

    if let Err(error) = transcribe_current(&app, &state).await {
        tracing::warn!(target: "import", code = ?error.code, "file transcription did not settle");
    }
}

fn remove_import_wav(path: &std::path::Path) {
    if path.exists() {
        if let Err(error) = std::fs::remove_file(path) {
            // The temporary directory is purged at startup, so this is a delay,
            // not a leak.
            tracing::warn!(target: "import", kind = ?error.kind(), "temporary import audio not removed");
        }
    }
}

/// Watches the live recording for the two conditions the user cannot signal:
/// the five-minute ceiling (AC-AAT-capture-02) and a device that disappeared
/// under the recording (AC-AAT-capture-06).
///
/// Both are read from the audio thread's own handle. An earlier version
/// compared a counter the coordinator was never fed, which silently disabled
/// the ceiling entirely.
fn spawn_capture_watchdog(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let should_finish = {
                let state = app.state::<AppState>();
                let flow = state.flow.lock().await;
                if flow.stage() != quick_flow::CaptureStage::Recording {
                    return;
                }
                flow.recording_reached_limit() || flow.recording_device_lost()
            };
            if should_finish {
                let _ = finish_capture(app.clone()).await;
                return;
            }
        }
    });
}

/// Opens the explain flow.
///
/// Single entry point for the titlebar button, the tray item and the global
/// accelerator, for the same reason `begin_capture` is: a gesture must not
/// depend on the window being mounted and listening.
///
/// The order here is the whole of AC-AAT-explain-01. The clipboard is read
/// exactly once, and the snapshot is validated *before* a client exists, before
/// a key is read and before a socket is opened. Nothing here observes the
/// clipboard outside this call: there is no watcher, no polling and no
/// subscription — one gesture, one read.
pub async fn begin_explain(app: AppHandle) -> AppResult<QuickFlowSnapshot> {
    let state = app.state::<AppState>();

    {
        let mut flow = state.flow.lock().await;
        if let GestureOutcome::AlreadyActive(_) = flow.request_explain() {
            let snapshot = flow.snapshot();
            let busy = snapshot.busy_reason.clone();
            drop(flow);
            desktop::focus_main_window(&app);
            broadcast(&app, &snapshot);
            if let Some(reason) = busy.as_deref() {
                notify(&app, reason);
            }
            return Ok(snapshot);
        }
    }

    // The flow is claimed. Every path from here either opens it or releases the
    // claim, otherwise the coordinator stays busy forever.
    let llm = { state.settings.lock().await.llm.clone() };

    if !llm.is_configured() {
        return release_explain_claim(&app, &state, AppError::new(ErrorCode::LlmNotConfigured))
            .await;
    }
    if let Err(error) = llm.validate() {
        return release_explain_claim(&app, &state, error).await;
    }

    let source = match app.clipboard().read_text() {
        Ok(text) => text,
        Err(error) => {
            tracing::warn!(target: "clipboard", error = %error, "clipboard did not yield text");
            return release_explain_claim(&app, &state, AppError::new(ErrorCode::ClipboardNotText))
                .await;
        }
    };

    let source = match ExplainFlow::accept_source(&source) {
        Ok(source) => source,
        Err(error) => return release_explain_claim(&app, &state, error).await,
    };

    let (opening, generation) = {
        let mut flow = state.flow.lock().await;
        let opening = flow.explain.opened(
            source,
            llm.destination(),
            llm.trusted(),
            llm.consent_granted(),
        );
        let generation = flow.explain.generation();
        let snapshot = flow.snapshot();
        drop(flow);

        desktop::focus_main_window(&app);
        broadcast(&app, &snapshot);
        (opening, generation)
    };

    if opening == ExplainOpening::Sending {
        spawn_explanation(app.clone(), generation);
    }

    // Bound to a local on purpose: as a tail expression the guard would outlive
    // `state`, which borrows `app`, and the borrow checker refuses it.
    let snapshot = state.flow.lock().await.snapshot();
    Ok(snapshot)
}

/// Releases a claim that never became a flow, reports the reason and leaves the
/// coordinator idle.
async fn release_explain_claim(
    app: &AppHandle,
    state: &State<'_, AppState>,
    error: AppError,
) -> AppResult<QuickFlowSnapshot> {
    let mut flow = state.flow.lock().await;
    flow.explain.claim_failed();
    let snapshot = flow.snapshot();
    drop(flow);
    broadcast(app, &snapshot);
    Err(error)
}

#[tauri::command]
async fn explain_request(app: AppHandle) -> AppResult<QuickFlowSnapshot> {
    begin_explain(app).await
}

/// The user pressed Send on the preview.
///
/// `remember` turns on trusted mode for this destination. Consent is recorded
/// either way: after this, the destination is authorised and the preview stops
/// calling itself a first use, even when the user still wants to see it.
#[tauri::command]
async fn explain_confirm(app: AppHandle, remember: bool) -> AppResult<QuickFlowSnapshot> {
    let state = app.state::<AppState>();

    {
        let mut settings = state.settings.lock().await;
        let mut llm = settings.llm.clone();
        llm.grant_consent(remember);
        let candidate = AppSettings {
            llm,
            ..settings.clone()
        };
        // A consent that could not be written is not consent: failing here keeps
        // the preview on screen instead of sending under an authorisation that
        // will be gone at the next launch.
        candidate.save(state.settings_path())?;
        *settings = candidate;
    }

    let generation = {
        let mut flow = state.flow.lock().await;
        let generation = flow.explain.confirmed()?;
        let snapshot = flow.snapshot();
        drop(flow);
        broadcast(&app, &snapshot);
        generation
    };

    spawn_explanation(app.clone(), generation);
    let snapshot = state.flow.lock().await.snapshot();
    Ok(snapshot)
}

#[tauri::command]
async fn explain_regenerate(app: AppHandle) -> AppResult<QuickFlowSnapshot> {
    let state = app.state::<AppState>();

    let generation = {
        let mut flow = state.flow.lock().await;
        let generation = flow.explain.regenerated()?;
        let snapshot = flow.snapshot();
        drop(flow);
        broadcast(&app, &snapshot);
        generation
    };

    spawn_explanation(app.clone(), generation);
    let snapshot = state.flow.lock().await.snapshot();
    Ok(snapshot)
}

/// Cancel at any stage.
///
/// When the text has already been transmitted the user is told so, plainly.
/// Cancel stops the app from using the answer; it cannot reach into the
/// provider and unsend anything, and pretending otherwise would be the more
/// comfortable lie (AC-AAT-explain-02).
#[tauri::command]
async fn explain_cancel(app: AppHandle) -> AppResult<QuickFlowSnapshot> {
    let state = app.state::<AppState>();

    let (snapshot, already_sent) = {
        let mut flow = state.flow.lock().await;
        let already_sent = flow.explain.cancel_leaves_data_sent();
        flow.explain.reset();
        (flow.snapshot(), already_sent)
    };

    broadcast(&app, &snapshot);
    if already_sent {
        notify(
            &app,
            "Cancelado. O texto já havia sido enviado ao provedor e não pode ser recolhido; a resposta foi descartada.",
        );
    }
    Ok(snapshot)
}

/// Copies the explanation. The source is not touched: Copy on this card means
/// the generated text, which is what the card is showing.
#[tauri::command]
async fn explain_copy(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    let explanation = {
        let flow = state.flow.lock().await;
        flow.explain
            .explanation()
            .map(str::to_string)
            .ok_or_else(|| AppError::new(ErrorCode::InvalidTransition))?
    };

    app.clipboard().write_text(explanation).map_err(|error| {
        tracing::warn!(target: "clipboard", error = %error, "clipboard write failed");
        AppError::new(ErrorCode::ClipboardFailed)
    })
}

/// Saves the explanation together with the source that produced it.
///
/// The pair is written in one row, so the relationship is a fact about the idea
/// rather than a convention the UI has to maintain (AC-AAT-explain-04).
#[tauri::command]
async fn explain_save(
    app: AppHandle,
    state: State<'_, AppState>,
    operation_id: String,
) -> AppResult<SaveOutcome> {
    let (explanation, generated_by, source) = {
        let flow = state.flow.lock().await;
        let result = flow
            .explain
            .result()
            .ok_or_else(|| AppError::new(ErrorCode::InvalidTransition))?;
        let source = flow
            .explain
            .source()
            .ok_or_else(|| AppError::new(ErrorCode::InvalidTransition))?;
        (
            result.explanation.clone(),
            result.generated_by.clone(),
            source.to_string(),
        )
    };

    let outcome = library::persist_explanation(
        &state.pool,
        library::NewExplanation {
            explanation: &explanation,
            source_text: &source,
            generated_by: &generated_by,
            operation_id: &operation_id,
        },
    )
    .await?;

    let snapshot = {
        let mut flow = state.flow.lock().await;
        flow.explain.reset();
        flow.snapshot()
    };
    broadcast(&app, &snapshot);

    Ok(SaveOutcome {
        idea_id: outcome.idea_id,
        created: outcome.created,
        clipboard_updated: false,
    })
}

/// Runs one generation off the coordinator lock.
fn spawn_explanation(app: AppHandle, generation: u64) {
    tauri::async_runtime::spawn(async move {
        run_explanation(app, generation).await;
    });
}

/// One request, start to finish.
///
/// Every failure lands in `flow.explain.failed` under its generation, so a
/// request the user abandoned cannot repaint the window, and nothing partial is
/// ever persisted — the explanation only reaches the library through an explicit
/// Save on a completed result.
async fn run_explanation(app: AppHandle, generation: u64) {
    let state = app.state::<AppState>();

    let llm = { state.settings.lock().await.llm.clone() };
    let generated_by = llm.destination();

    let Some(source) = ({
        let flow = state.flow.lock().await;
        flow.explain.source_for(generation)
    }) else {
        // The user cancelled or regenerated while this task was starting.
        return;
    };

    let key = match state.secrets.read(LLM_ACCOUNT) {
        Ok(Some(key)) => key,
        Ok(None) => {
            return fail_explain(
                &app,
                &state,
                generation,
                AppError::new(ErrorCode::LlmKeyMissing),
            )
            .await
        }
        Err(error) => return fail_explain(&app, &state, generation, error).await,
    };

    let client = match OpenAiCompatibleClient::new(&llm.endpoint, &llm.model, &key) {
        Ok(client) => client,
        Err(error) => return fail_explain(&app, &state, generation, error).await,
    };

    // The point of no return. Marked before the call, not after: a Cancel racing
    // the send must err towards "it may already be out there".
    {
        let mut flow = state.flow.lock().await;
        flow.explain.transmission_started(generation);
        let snapshot = flow.snapshot();
        drop(flow);
        broadcast(&app, &snapshot);
    }

    let started = std::time::Instant::now();
    match client.explain(&source).await {
        Ok(explanation) => {
            let mut flow = state.flow.lock().await;
            flow.explain
                .completed(generation, explanation, generated_by);
            let snapshot = flow.snapshot();
            drop(flow);
            state.events.record(
                Event::ok(EventKind::ExplainCompleted)
                    .with_duration(started.elapsed().as_millis() as u64),
            );
            broadcast(&app, &snapshot);
        }
        Err(error) => {
            state.events.record(
                Event::failed(EventKind::ExplainCompleted, error.code)
                    .with_duration(started.elapsed().as_millis() as u64),
            );
            fail_explain(&app, &state, generation, error).await
        }
    }
}

async fn fail_explain(
    app: &AppHandle,
    state: &State<'_, AppState>,
    generation: u64,
    error: AppError,
) {
    let mut flow = state.flow.lock().await;
    flow.explain.failed(generation, &error);
    let snapshot = flow.snapshot();
    drop(flow);
    broadcast(app, &snapshot);
}

/// Terminates the process after the user confirmed, releasing the temporary
/// audio first. Tray Exit routes here through the confirmation when work is in
/// progress (AC-AAT-standalone-02).
#[tauri::command]
async fn app_exit(app: AppHandle) -> AppResult<()> {
    {
        let state = app.state::<AppState>();
        let mut flow = state.flow.lock().await;
        flow.reset();
    }
    let state = app.state::<AppState>();
    state.storage.purge_temp_audio();
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn capture_stop(app: AppHandle) -> AppResult<QuickFlowSnapshot> {
    finish_capture(app).await
}

/// Stop, drain, materialise and transcribe. Shared by the Stop button and the
/// five-minute watchdog so both take exactly the same path.
async fn finish_capture(app: AppHandle) -> AppResult<QuickFlowSnapshot> {
    let state = app.state::<AppState>();

    let handle = {
        let mut flow = state.flow.lock().await;
        if flow.stage() != quick_flow::CaptureStage::Recording {
            return Ok(flow.snapshot());
        }
        // The hotkey and five-minute watchdog can reach Stop together.
        let Some(handle) = flow.take_handle() else {
            return Ok(flow.snapshot());
        };
        if desktop::is_dictating(&app) {
            app.state::<desktop::DictationState>()
                .stopping
                .store(true, std::sync::atomic::Ordering::Release);
        }
        handle
    };

    // Joining the capture thread blocks; keep it off the async runtime.
    let captured = tauri::async_runtime::spawn_blocking(move || handle.finish())
        .await
        .map_err(|error| {
            tracing::error!(target: "capture", error = %error, "capture join task failed");
            AppError::new(ErrorCode::Internal)
        })?;

    let captured = match captured {
        Ok(audio) => audio,
        Err(error) => return fail_capture(&app, &state, error).await,
    };

    if captured.is_silent() {
        return fail_capture(&app, &state, AppError::new(ErrorCode::SilentCapture)).await;
    }

    let wav_path = state.temp_wav_path();
    if let Err(error) = captured.write_wav(&wav_path) {
        return fail_capture(&app, &state, error).await;
    }

    {
        let mut flow = state.flow.lock().await;
        flow.transcription_started(wav_path.clone(), captured.duration_ms)?;
        let snapshot = flow.snapshot();
        drop(flow);
        broadcast(&app, &snapshot);
    }

    transcribe_current(&app, &state).await
}

#[tauri::command]
async fn capture_retry_transcription(app: AppHandle) -> AppResult<QuickFlowSnapshot> {
    let state = app.state::<AppState>();
    {
        let mut flow = state.flow.lock().await;
        flow.transcription_retried()?;
        let snapshot = flow.snapshot();
        drop(flow);
        broadcast(&app, &snapshot);
    }
    transcribe_current(&app, &state).await
}

async fn transcribe_current(
    app: &AppHandle,
    state: &State<'_, AppState>,
) -> AppResult<QuickFlowSnapshot> {
    // Registered before the stage is read, so a Cancel that lands anywhere from
    // here on is seen: before the check it shows as a non-Transcribing stage,
    // after it as a wake (`QuickFlowCoordinator::cancel_signal`).
    let signal = state.flow.lock().await.cancel_signal();
    let cancelled = signal.notified();
    tokio::pin!(cancelled);
    cancelled.as_mut().enable();

    let wav_path = {
        let flow = state.flow.lock().await;
        if flow.stage() != quick_flow::CaptureStage::Transcribing {
            return Ok(flow.snapshot());
        }
        flow.temp_wav().cloned()
    };
    let Some(wav_path) = wav_path else {
        return fail_capture(app, state, AppError::new(ErrorCode::TranscriptionFailed)).await;
    };

    // The budget this feeds is not a flat ceiling: the PRD scopes it to
    // "capturas de ate 60 segundos", and a three-minute recording is simply
    // outside what it promises. Without the capture size in the log the
    // benchmark cannot honour that scope, so it averaged every length together
    // and failed the gate on work the budget never covered.
    //
    // The size stands in for the length because the format is fixed upstream:
    // 16 kHz mono 16-bit, so 32 000 bytes is one second. Recording the bytes
    // keeps the log to sizes and durations — no new kind of fact about what
    // the user said.
    let captured_bytes = std::fs::metadata(&wav_path).map(|meta| meta.len()).ok();

    // Measured here rather than inside the provider: what the budget is about
    // is the wait the user actually sits through, which includes reading the
    // file and starting the sidecar (AC-AAT-experience-06).
    let started = std::time::Instant::now();

    let record = |event: Event| {
        state.events.record(match captured_bytes {
            Some(bytes) => event.with_bytes(bytes),
            None => event,
        });
    };

    let outcome = tokio::select! {
        outcome = state.stt.transcribe(&wav_path) => outcome,
        () = &mut cancelled => {
            // Dropping the transcription future kills the sidecar through
            // `kill_on_drop`. Whoever cancelled already reset and broadcast.
            tracing::info!(target: "stt", "transcription cancelled; sidecar stopped");
            return Ok(state.flow.lock().await.snapshot());
        }
    };

    match outcome {
        Ok(transcription) => {
            let mut flow = state.flow.lock().await;
            flow.transcription_completed(transcription.text, transcription.language)?;
            let snapshot = flow.snapshot();
            drop(flow);
            record(
                Event::ok(EventKind::TranscriptionCompleted)
                    .with_duration(started.elapsed().as_millis() as u64),
            );
            broadcast(app, &snapshot);
            desktop::complete_dictation(app, &snapshot).await;
            Ok(snapshot)
        }
        Err(error) => {
            record(
                Event::failed(EventKind::TranscriptionCompleted, error.code)
                    .with_duration(started.elapsed().as_millis() as u64),
            );
            fail_capture(app, state, error).await
        }
    }
}

async fn fail_capture(
    app: &AppHandle,
    state: &State<'_, AppState>,
    error: AppError,
) -> AppResult<QuickFlowSnapshot> {
    let mut flow = state.flow.lock().await;
    flow.failed(&error);
    let snapshot = flow.snapshot();
    drop(flow);
    broadcast(app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
async fn capture_cancel(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<QuickFlowSnapshot> {
    state.insertion.clear();
    let mut flow = state.flow.lock().await;
    flow.reset();
    let snapshot = flow.snapshot();
    drop(flow);
    broadcast(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
async fn capture_discard(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<QuickFlowSnapshot> {
    state.insertion.clear();
    let mut flow = state.flow.lock().await;
    flow.reset();
    let snapshot = flow.snapshot();
    drop(flow);
    broadcast(&app, &snapshot);
    Ok(snapshot)
}

fn validated_capture_text(final_text: &str) -> AppResult<&str> {
    let text = final_text.trim();
    if text.is_empty() || text.chars().count() > library::TEXT_MAX_CHARS {
        return Err(AppError::with_message(
            ErrorCode::InvalidInput,
            "O texto final precisa ter entre 1 e 100.000 caracteres.",
        ));
    }
    Ok(text)
}

/// Copy only: writes the clipboard and closes the flow without persisting.
#[tauri::command]
async fn capture_copy(
    app: AppHandle,
    state: State<'_, AppState>,
    final_text: String,
) -> AppResult<()> {
    let text = validated_capture_text(&final_text)?;

    app.clipboard()
        .write_text(text.to_string())
        .map_err(|error| {
            tracing::warn!(target: "clipboard", error = %error, "clipboard write failed");
            AppError::new(ErrorCode::ClipboardFailed)
        })?;

    state.insertion.clear();
    let mut flow = state.flow.lock().await;
    flow.reset();
    let snapshot = flow.snapshot();
    drop(flow);
    broadcast(&app, &snapshot);
    Ok(())
}

/// Copies the reviewed text, restores the exact external target and sends one
/// Ctrl+V. Clipboard is the durable fallback and therefore always precedes
/// every focus/input side effect (AC-AAT-capture-07/08).
#[tauri::command]
async fn capture_insert(
    app: AppHandle,
    state: State<'_, AppState>,
    final_text: String,
) -> AppResult<()> {
    let text = validated_capture_text(&final_text)?;
    {
        let flow = state.flow.lock().await;
        let snapshot = flow.snapshot();
        if snapshot.capture.stage != quick_flow::CaptureStage::Result
            || !snapshot.capture.can_insert
        {
            return Err(AppError::new(ErrorCode::TextTargetUnavailable));
        }
    }

    let lease = state.insertion.begin()?;
    if let Err(error) = app.clipboard().write_text(text.to_string()) {
        state.insertion.finish(true);
        tracing::warn!(target: "clipboard", error = %error, "clipboard write failed before insertion");
        return Err(AppError::new(ErrorCode::ClipboardFailed));
    }

    let outcome =
        tauri::async_runtime::spawn_blocking(move || text_insertion::insert_into_target(&lease))
            .await
            .unwrap_or(Err(text_insertion::InsertionFailure::Unsupported));

    match outcome {
        Ok(()) => {
            state.insertion.finish(false);
            let snapshot = {
                let mut flow = state.flow.lock().await;
                flow.reset();
                flow.snapshot()
            };
            broadcast(&app, &snapshot);
            Ok(())
        }
        Err(failure) => {
            state.insertion.finish(false);
            let snapshot = {
                let mut flow = state.flow.lock().await;
                flow.set_can_insert(false);
                flow.snapshot()
            };
            broadcast(&app, &snapshot);
            if !desktop::is_dictating(&app) {
                desktop::focus_main_window(&app);
            }
            Err(AppError::with_message(
                ErrorCode::TextInsertionFailed,
                failure.user_message(),
            ))
        }
    }
}

/// Save and Copy & Save.
///
/// The clipboard is written only after the idea is durably persisted, so a
/// failed save leaves the previous clipboard content intact
/// (AC-AAT-capture-04).
#[tauri::command]
async fn capture_save(
    app: AppHandle,
    state: State<'_, AppState>,
    request: SaveCaptureRequest,
) -> AppResult<SaveOutcome> {
    // The critical section only reads what the write needs. Holding the
    // coordinator across the transaction and the audio copy would block the
    // watchdog, Stop and every snapshot for the duration of disk I/O.
    let (result, temp_wav) = {
        let mut flow = state.flow.lock().await;
        flow.saving_started()?;
        let Some(result) = flow.snapshot().capture.result.clone() else {
            flow.saving_finished();
            return Err(AppError::new(ErrorCode::InvalidTransition));
        };
        (result, flow.temp_wav().cloned())
    };

    let outcome = library::persist_capture(
        &state.pool,
        library::NewCapture {
            final_text: &request.final_text,
            raw_transcript: &result.raw_transcript,
            duration_ms: result.duration_ms as i64,
            temp_audio: temp_wav.as_deref(),
            keep_audio: request.keep_audio,
            operation_id: &request.operation_id,
            kept_audio_dir: &state.storage.kept_audio_dir(),
        },
    )
    .await;

    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(error) => {
            // The result stays open so the user keeps the text and can retry.
            let snapshot = {
                let mut flow = state.flow.lock().await;
                flow.saving_finished();
                flow.snapshot()
            };
            broadcast(&app, &snapshot);
            return Err(error);
        }
    };

    let mut clipboard_updated = false;
    if request.copy_to_clipboard {
        match app
            .clipboard()
            .write_text(request.final_text.trim().to_string())
        {
            Ok(()) => clipboard_updated = true,
            Err(error) => {
                // The idea is already durable. Reporting the clipboard failure
                // is honest; rolling the idea back would lose real work.
                tracing::warn!(target: "clipboard", error = %error, "clipboard write failed after save");
            }
        }
    }

    let snapshot = {
        let mut flow = state.flow.lock().await;
        flow.saving_finished();
        // reset() removes the temporary audio; a kept copy was already promoted
        // into the managed directory inside the transaction.
        flow.reset();
        flow.snapshot()
    };
    state.insertion.clear();
    broadcast(&app, &snapshot);

    Ok(SaveOutcome {
        idea_id: outcome.idea_id,
        created: outcome.created,
        clipboard_updated,
    })
}

// ---------------------------------------------------------------------------
// Bootstrap
// ---------------------------------------------------------------------------

/// Resolves the storage root, opens the database and loads the provider
/// manifest. Extracted so integration tests can build the same state against a
/// temporary directory.
pub async fn initialise(
    storage_root: StorageRoot,
    manifest_path: &std::path::Path,
) -> AppResult<AppState> {
    initialise_with_secrets(storage_root, manifest_path, Arc::new(KeyringStore::new())).await
}

/// Same bootstrap with the credential store supplied.
///
/// `tests/llm_boundary.rs` uses this so the explain flow can be driven end to
/// end without writing into the machine's real Credential Manager — a test that
/// leaves credentials behind on the developer's account is not a test anyone
/// should have to run twice.
pub async fn initialise_with_secrets(
    storage_root: StorageRoot,
    manifest_path: &std::path::Path,
    secrets: Arc<dyn SecretStore>,
) -> AppResult<AppState> {
    storage_root.prepare()?;
    let pool = storage::open_pool(&storage_root.database_path()).await?;
    let models = Arc::new(ModelStore::load(manifest_path, &storage_root.models_dir())?);
    Ok(AppState::new(pool, storage_root, models, secrets))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("AUDIOTEXT_LOG")
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(true)
        .init();

    tauri::Builder::default()
        // single-instance must be registered before anything that would be
        // duplicated by a second launch: tray, hotkeys and provider workers.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            desktop::focus_main_window(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let handle = app.handle().clone();

            let storage_root = StorageRoot::new(
                app.path()
                    .app_data_dir()
                    .expect("o Windows não forneceu um diretório de dados do aplicativo"),
            );
            let manifest_path = app
                .path()
                .resolve(
                    "resources/providers/whisper.json",
                    tauri::path::BaseDirectory::Resource,
                )
                .expect("manifesto de providers ausente no pacote");

            let state = tauri::async_runtime::block_on(initialise(storage_root, &manifest_path))
                .map_err(|error| {
                    tracing::error!(target: "boot", error = %error, "initialisation failed");
                    std::io::Error::other(error.message)
                })?;

            let settings =
                tauri::async_runtime::block_on(async { state.settings.lock().await.clone() });
            app.manage(state);

            desktop::build_dictation_window(&handle)?;
            desktop::attach_window_behaviour(&handle);
            desktop::build_tray(&handle)?;

            let registrations = desktop::register_hotkeys(
                &handle,
                &settings.capture_hotkey,
                &settings.explain_hotkey,
            );
            let managed = handle.state::<AppState>();
            tauri::async_runtime::block_on(async {
                *managed.hotkeys.lock().await = registrations;
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop::dictation_ready,
            desktop::dictation_cancel,
            app_snapshot,
            library_search,
            library_facets,
            library_get,
            library_create_manual,
            library_update,
            library_set_status,
            library_delete,
            library_copy,
            library_set_collection,
            library_set_tags,
            library_suggest_organisation,
            library_audio,
            library_remove_audio,
            collection_create,
            collection_rename,
            collection_set_status,
            data_export,
            data_restore,
            data_exports_dir,
            data_log_tail,
            data_copy_path,
            providers_detail,
            provider_install,
            provider_verify,
            provider_remove,
            provider_test,
            speak_prepare,
            focus_main_window,
            settings_update_hotkeys,
            settings_update_theme,
            settings_update_llm,
            settings_set_llm_key,
            settings_clear_llm_key,
            settings_set_trusted_mode,
            models_install,
            explain_request,
            explain_confirm,
            explain_regenerate,
            explain_cancel,
            explain_copy,
            explain_save,
            app_exit,
            capture_start,
            capture_stop,
            capture_cancel,
            capture_discard,
            capture_retry_transcription,
            capture_copy,
            capture_insert,
            capture_save,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o AIOSON AudioText");
}

#[cfg(test)]
mod capture_command_tests {
    use super::*;

    /// SEC-SBD-01 / AC-AAT-capture-08: insertion rejects empty input at the
    /// Rust command boundary before clipboard, focus or SendInput.
    #[test]
    fn insertion_text_rejects_whitespace() {
        assert_eq!(
            validated_capture_text("  \n ").unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    /// Character count, not bytes: Unicode at the declared limit is accepted,
    /// and one more character is rejected before any side effect.
    #[test]
    fn insertion_text_enforces_the_server_side_character_limit() {
        let at_limit = "á".repeat(library::TEXT_MAX_CHARS);
        assert_eq!(validated_capture_text(&at_limit).unwrap(), at_limit);

        let over_limit = "á".repeat(library::TEXT_MAX_CHARS + 1);
        assert_eq!(
            validated_capture_text(&over_limit).unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }
}
