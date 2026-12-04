import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type {
  AppSettings,
  AppSnapshot,
  AssetProgress,
  AssetState,
  CaptureLevelEvent,
  CollectionSummary,
  CreateIdeaRequest,
  ExportOutcome,
  HotkeyRegistration,
  IdeaDetail,
  IdeaFilter,
  IdeaStatus,
  IdeaSummary,
  LibraryFacets,
  LlmStatus,
  OrganisationSuggestion,
  ProviderDetail,
  ProviderTestResult,
  QuickFlowSnapshot,
  RestoreOutcome,
  SaveCaptureRequest,
  SpeechPlan,
  SaveOutcome,
  ThemePreference,
} from './types'

/**
 * The only door between React and Rust.
 *
 * Components must not import `invoke` directly: routing every intent through
 * here keeps the command surface enumerable, keeps error shapes uniform, and
 * makes the boundary trivially mockable in Vitest without pretending a mock is
 * evidence the real app works.
 */

/** Error carrying the machine code Rust returned, not a stringified debug dump. */
export class BridgeError extends Error {
  readonly code: string

  constructor(code: string, message: string) {
    super(message)
    this.name = 'BridgeError'
    this.code = code
  }
}

interface RustErrorShape {
  code: string
  message: string
}

function isRustError(value: unknown): value is RustErrorShape {
  return (
    typeof value === 'object' &&
    value !== null &&
    typeof (value as RustErrorShape).code === 'string' &&
    typeof (value as RustErrorShape).message === 'string'
  )
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (raw) {
    if (isRustError(raw)) {
      throw new BridgeError(raw.code, raw.message)
    }
    // A non-typed rejection means the boundary itself broke. Surface it as such
    // rather than inventing a friendly message that hides a real defect.
    throw new BridgeError('bridge_failure', String(raw))
  }
}

export const bridge = {
  /** Initial projection for the shell: settings, providers, hotkeys, flow state. */
  appSnapshot: () => call<AppSnapshot>('app_snapshot'),

  /**
   * Lists one lifecycle state, narrowed by any combination of filters.
   *
   * The whole filter travels as one object because the filters combine: sending
   * them as separate arguments would make "which ones are set" a question this
   * file answers, and the empty-slice recovery depends on Rust knowing the
   * answer (AC-AAT-organize-01).
   */
  searchIdeas: (filter: IdeaFilter) => call<IdeaSummary[]>('library_search', { filter }),

  /** Collections and tags for the filter controls, in one read. */
  libraryFacets: () => call<LibraryFacets>('library_facets'),

  getIdea: (id: string) => call<IdeaDetail>('library_get', { id }),

  /** Manual entry: the third way into the library (AC-AAT-library-01). */
  createIdea: (request: CreateIdeaRequest) =>
    call<SaveOutcome>('library_create_manual', { request }),

  /**
   * Edits title and final text. Rust returns the row as written, so the window
   * renders what is on disk instead of what it hoped to send. The raw transcript
   * and the clipboard source are not editable and are not sent.
   */
  updateIdea: (id: string, title: string, finalText: string) =>
    call<IdeaDetail>('library_update', { id, title, finalText }),

  /**
   * Archive, trash and restore. The legal moves live in Rust's transition table,
   * so a button that should not exist fails at the boundary instead of silently
   * doing something else (AC-AAT-library-03).
   */
  setIdeaStatus: (id: string, status: IdeaStatus) =>
    call<IdeaDetail>('library_set_status', { id, status }),

  /** Permanent deletion. Only reachable from the trash, and only after the
   * window has confirmed. Rust proves the kept audio is gone before it removes
   * the row. */
  deleteIdea: (id: string) => call<void>('library_delete', { id }),

  /** Copies the idea's final text. The clipboard stays on the Rust side. */
  copyIdea: (id: string) => call<void>('library_copy', { id }),

  /**
   * Files the idea under a collection, or takes it out of the one it is in.
   * `null` means "no collection" — the same call, so the window never needs a
   * second command whose absence would mean something different.
   */
  setIdeaCollection: (id: string, collectionId: string | null) =>
    call<IdeaDetail>('library_set_collection', { id, collectionId }),

  /**
   * Replaces the whole tag set. Replacement rather than add/remove: two
   * commands whose result depends on the order they arrive in is how a tag the
   * user deleted comes back (AC-AAT-organize-03).
   */
  setIdeaTags: (id: string, tags: string[]) => call<IdeaDetail>('library_set_tags', { id, tags }),

  /**
   * Reads the kept recording of a voice idea (AC-AAT-data-06).
   *
   * Comes back as raw bytes rather than JSON — a five-minute WAV as an array of
   * numbers would be an order of magnitude larger than the file. The window
   * gets audio for one idea it asked for; it still never learns a path.
   */
  ideaAudio: (id: string) => call<ArrayBuffer>('library_audio', { id }),

  /** Drops the kept recording without touching the text. */
  removeIdeaAudio: (id: string) => call<IdeaDetail>('library_remove_audio', { id }),

  /** Writes a readable package of the whole library. */
  exportLibrary: () => call<ExportOutcome>('data_export'),

  /** Applies a package. The path is typed by the user; Rust validates it whole. */
  restoreLibrary: (path: string) => call<RestoreOutcome>('data_restore', { path }),

  exportsDir: () => call<string>('data_exports_dir'),

  /** The last recorded events, verbatim, for the privacy panel. */
  logTail: (limit: number) => call<string[]>('data_log_tail', { limit }),

  /** Copies a path this app produced. Rust checks it names its own directory. */
  copyExportPath: (path: string) => call<void>('data_copy_path', { path }),

  createCollection: (name: string) => call<CollectionSummary>('collection_create', { name }),

  renameCollection: (id: string, name: string) =>
    call<CollectionSummary>('collection_rename', { id, name }),

  /** Archive and restore. Ideas are untouched by design (AC-AAT-organize-02). */
  setCollectionStatus: (id: string, status: 'active' | 'archived') =>
    call<CollectionSummary>('collection_set_status', { id, status }),

  /**
   * Asks the configured model how this idea could be organised. Nothing is
   * written: the answer is a proposal the user applies field by field
   * (AC-AAT-organize-04).
   */
  suggestOrganisation: (id: string) =>
    call<OrganisationSuggestion>('library_suggest_organisation', { id }),

  /** Starts a toggle recording. Rejects with `flow_busy` if one is already active. */
  startCapture: () => call<QuickFlowSnapshot>('capture_start'),

  /** Stops recording and moves to transcription. */
  stopCapture: () => call<QuickFlowSnapshot>('capture_stop'),

  /** Discards buffer and job without creating an idea. */
  cancelCapture: () => call<QuickFlowSnapshot>('capture_cancel'),

  /** Re-runs transcription over the temporary audio still on disk. */
  retryTranscription: () => call<QuickFlowSnapshot>('capture_retry_transcription'),

  /** Removes the temporary audio and closes the flow. */
  discardCapture: () => call<QuickFlowSnapshot>('capture_discard'),

  /** Copy only: writes the clipboard and closes the flow without persisting. */
  copyCapture: (finalText: string) => call<void>('capture_copy', { finalText }),

  /** Copies first, then asks Rust to paste once into the validated prior field. */
  insertCapture: (finalText: string) => call<void>('capture_insert', { finalText }),

  /** Save and Copy & Save. Persistence always precedes any clipboard write. */
  saveCapture: (request: SaveCaptureRequest) =>
    call<SaveOutcome>('capture_save', { request }),

  /** Brings the existing window forward; used by the tray and second launch. */
  focusWindow: () => call<void>('focus_main_window'),

  /**
   * Remaps both accelerators. Rust validates and re-registers them; a
   * registration the OS refuses comes back as `registered: false` with a
   * reason, never as a silent success.
   */
  updateHotkeys: (captureHotkey: string, explainHotkey: string) =>
    call<HotkeyRegistration[]>('settings_update_hotkeys', { captureHotkey, explainHotkey }),

  /**
   * Pins the theme or hands it back to Windows. Returns the settings Rust
   * actually wrote, so the UI reflects what is on disk rather than what it
   * hoped to send.
   */
  updateTheme: (theme: ThemePreference) => call<AppSettings>('settings_update_theme', { theme }),


  /** Downloads the pinned sidecar and model after explicit consent. */
  installModels: (consent: boolean) => call<void>('models_install', { consent }),

  /** Status, destination, language, model, local size and last error. */
  providersDetail: () => call<ProviderDetail[]>('providers_detail'),

  /**
   * Install and Repair (AC-AAT-providers-03). `consent` must be an explicit
   * decision taken after seeing the size and the origin; Rust refuses without
   * it rather than trusting this file to have asked.
   */
  installAsset: (assetId: string, consent: boolean, repair = false) =>
    call<void>('provider_install', { assetId, consent, repair }),

  verifyAsset: (assetId: string) => call<AssetState>('provider_verify', { assetId }),

  removeAsset: (assetId: string) => call<void>('provider_remove', { assetId }),

  /** Checks a provider with a fixed sample, never with the user's content. */
  testProvider: (provider: 'stt' | 'llm' | 'tts') =>
    call<ProviderTestResult>('provider_test', { provider }),

  /**
   * Runs the explain gesture through the coordinator. Rust reads the clipboard
   * exactly once, validates the snapshot and decides between the preview and an
   * immediate send — the titlebar button, the tray item and the accelerator all
   * land here so none of them can reach a different state machine.
   */
  requestExplain: () => call<QuickFlowSnapshot>('explain_request'),

  /**
   * Sends the snapshot after the user saw it and its destination. `remember`
   * turns on trusted mode; consent is recorded for this destination either way.
   */
  confirmExplain: (remember: boolean) =>
    call<QuickFlowSnapshot>('explain_confirm', { remember }),

  /** Re-asks with the same snapshot. The clipboard is not read again. */
  regenerateExplain: () => call<QuickFlowSnapshot>('explain_regenerate'),

  /**
   * Cancels at any stage. It stops the app from using the answer; it cannot
   * unsend what already left, and Rust says so when that is the case.
   */
  cancelExplain: () => call<QuickFlowSnapshot>('explain_cancel'),

  /** Copies the generated explanation, not the source. */
  copyExplanation: () => call<void>('explain_copy'),

  /**
   * Prepares an explanation for playback (AC-AAT-speak-02).
   *
   * Rejects with `tts_not_ready` while no approved pt-BR voice is installed;
   * the caller keeps Copy and Save exactly as they were.
   */
  prepareSpeech: (text: string) => call<SpeechPlan>('speak_prepare', { text }),

  /** Saves the explanation together with the source that produced it. */
  saveExplanation: (operationId: string) =>
    call<SaveOutcome>('explain_save', { operationId }),

  /**
   * Sets the destination. Any change to provider, endpoint or model revokes the
   * consent attached to the previous one — Rust enforces that, not the UI.
   */
  updateLlm: (providerLabel: string, endpoint: string, model: string) =>
    call<LlmStatus>('settings_update_llm', { providerLabel, endpoint, model }),

  /**
   * Hands the key to the Windows Credential Manager. It is never read back:
   * every projection reports `hasKey`, never a value.
   */
  setLlmKey: (key: string) => call<LlmStatus>('settings_set_llm_key', { key }),

  clearLlmKey: () => call<LlmStatus>('settings_clear_llm_key'),

  setTrustedMode: (enabled: boolean) =>
    call<LlmStatus>('settings_set_trusted_mode', { enabled }),

  /**
   * Terminates the process. Only called after the user confirmed an Exit that
   * would interrupt a recording or a save; Rust releases the temporary audio
   * before exiting.
   */
  exitApp: () => call<void>('app_exit'),
}

/** Coordinator state pushed by Rust whenever the machine transitions. */
export function onQuickFlowChange(
  handler: (snapshot: QuickFlowSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<QuickFlowSnapshot>('quick-flow://state', (event) => handler(event.payload))
}

/**
 * Progress of a managed download (AC-AAT-providers-03).
 *
 * Three numbers and an id: nothing about the user travels on this channel, so a
 * progress bar cannot become a second place content leaks into.
 */
export function onAssetProgress(
  handler: (progress: AssetProgress) => void,
): Promise<UnlistenFn> {
  return listen<AssetProgress>('models://progress', (event) => handler(event.payload))
}

/** Live input level during recording. Drives the waveform and nothing else. */
export function onCaptureLevel(
  handler: (level: CaptureLevelEvent) => void,
): Promise<UnlistenFn> {
  return listen<CaptureLevelEvent>('capture://level', (event) => handler(event.payload))
}

/**
 * A sentence raised by a gesture that did not originate in the window — a tray
 * item or a global accelerator has no return value to render.
 */
export function onNotice(handler: (message: string) => void): Promise<UnlistenFn> {
  return listen<string>('notice://message', (event) => handler(event.payload))
}

/**
 * Whether files are being dragged over the window.
 *
 * Only the boolean crosses. The drop itself is taken by Rust from the native
 * window event and enters the capture flow there, so no path ever travels back
 * from the window through a command.
 */
export function onFileDrag(handler: (dragging: boolean) => void): Promise<UnlistenFn> {
  return Promise.all([
    listen('tauri://drag-enter', () => handler(true)),
    listen('tauri://drag-leave', () => handler(false)),
    listen('tauri://drag-drop', () => handler(false)),
  ]).then((unlisteners) => () => {
    for (const unlisten of unlisteners) unlisten()
  })
}

/**
 * Raised when Exit was chosen while a recording or a save was still running.
 * The window must confirm; nothing terminates until `bridge.exitApp()` runs.
 */
export function onExitRequested(handler: () => void): Promise<UnlistenFn> {
  return listen('app://exit-requested', () => handler())
}

/**
 * The frame, now that the window draws its own.
 *
 * Separate from `bridge` because these are not intents the coordinator knows
 * about: they are the three things the native titlebar used to do, and they go
 * to the same place the native buttons went. Kept here rather than in the
 * component so the one door rule still holds — nothing outside this module
 * reaches for a Tauri handle.
 */
export const windowChrome = {
  minimize: () => getCurrentWindow().minimize(),

  toggleMaximize: () => getCurrentWindow().toggleMaximize(),

  /**
   * Deliberately `close()` and not `hide()`.
   *
   * Rust intercepts `CloseRequested`, prevents it and hides to the tray
   * (`desktop::attach_window_behaviour`). Going through the same event keeps
   * this button and the accelerator on one path, instead of a second definition
   * of what closing means that would drift the first time that rule changes.
   */
  close: () => getCurrentWindow().close(),

  isMaximized: () => getCurrentWindow().isMaximized(),

  /**
   * Win+Up, a drag to the top edge and the snap gestures all maximise without
   * touching the button, so the glyph is reconciled from the window rather than
   * assumed from the last click.
   */
  onResized: (handler: () => void): Promise<UnlistenFn> =>
    getCurrentWindow().onResized(() => handler()),
}
