/**
 * DTOs shared with the Rust boundary.
 *
 * Every shape here has a serde counterpart in src-tauri/src. The frontend
 * sends intents and renders projections: it never owns audio, clipboard,
 * persistence, secrets or network. Keep these types narrow — a field that only
 * Rust needs must not leak into the UI.
 */

import type { ThemePreference } from './theme'

export type { ThemePreference }

/** Limits declared in the PRD "Trust and data boundaries" section. */
export const LIMITS = {
  captureMaxSeconds: 300,
  titleMaxChars: 200,
  ideaTextMaxChars: 100_000,
  /** Clipboard snapshot ceiling. Rust refuses anything above it before the network. */
  explainSourceMaxChars: 20_000,
  llmEndpointMaxChars: 2_000,
  llmModelMaxChars: 120,
  llmProviderLabelMaxChars: 60,
  llmKeyMaxChars: 512,
  collectionNameMaxChars: 80,
  tagNameMaxChars: 40,
  tagsPerIdea: 12,
  searchMaxChars: 500,
} as const

/**
 * Reserved values of the collection filter.
 *
 * The three cases are mutually exclusive, so they share one field: two fields
 * would allow "unassigned *and* collection X", a request with no meaning. Real
 * ids are UUIDs, so neither keyword can collide with one.
 */
export const COLLECTION_SCOPE = {
  all: 'all',
  unassigned: 'none',
} as const

export type IdeaOrigin = 'voice' | 'clipboard' | 'manual'

export type IdeaStatus = 'active' | 'archived' | 'trashed'

/** Coordinator states. Exactly one quick flow may be active at a time. */
export type QuickFlowKind = 'capture' | 'explain'

export type CaptureStage =
  | 'idle'
  | 'recording'
  | 'transcribing'
  | 'result'
  | 'failed'

export interface CaptureFailure {
  /** Stable machine code; the UI maps it to recovery copy. */
  code:
    | 'microphone_permission_denied'
    | 'microphone_unavailable'
    | 'microphone_lost'
    | 'silent_capture'
    | 'model_missing'
    | 'model_corrupted'
    | 'transcription_timeout'
    | 'transcription_failed'
    | 'text_insertion_failed'
    | 'storage_write_failed'
    | 'cancelled'
  /** pt-BR sentence already resolved by Rust; never a raw provider string. */
  message: string
  /** True while the temporary audio is still on disk and Retry can reuse it. */
  retryable: boolean
}

export interface CaptureResult {
  /** Read-only transcript exactly as STT produced it. */
  rawTranscript: string
  /** Editable text seeded from the raw transcript. */
  finalText: string
  durationMs: number
  language: string
  /** Present only while the temporary audio has not been discarded. */
  audioAvailable: boolean
}

export interface CaptureSnapshot {
  stage: CaptureStage
  elapsedMs: number
  /** Normalised 0..1 RMS from the live input; 0 when not recording. */
  level: number
  deviceName: string | null
  maxSeconds: number
  /** True only while Rust retains the validated external target. */
  canInsert: boolean
  result: CaptureResult | null
  failure: CaptureFailure | null
}

export type ExplainStage = 'idle' | 'preview' | 'generating' | 'result' | 'failed'

/**
 * Every failure the explain flow can surface. Each one has its own recovery in
 * the overlay, which is why Rust keeps them as distinct codes instead of one
 * generic error (AC-AAT-explain-05).
 */
export type ExplainFailureCode =
  | 'clipboard_not_text'
  | 'clipboard_empty'
  | 'source_too_large'
  | 'consent_required'
  | 'llm_not_configured'
  | 'llm_endpoint_rejected'
  | 'llm_key_missing'
  | 'llm_unauthorized'
  | 'llm_rate_limited'
  | 'llm_timeout'
  | 'llm_unreachable'
  | 'llm_provider_error'
  | 'llm_empty_response'
  | 'llm_response_too_large'
  | 'secret_store_failed'
  | 'cancelled'

export interface ExplainFailure {
  code: ExplainFailureCode
  /** pt-BR sentence already resolved by Rust; never raw provider output. */
  message: string
  /** True when the text had already left the machine when this failed. */
  transmitted: boolean
}

export interface ExplainResult {
  /** Plain text. Rendered inert — never as markup (AC-AAT-explain-03). */
  explanation: string
  /** Provider and model that produced it. Never a URL, never a key. */
  generatedBy: string
}

export interface ExplainSnapshot {
  stage: ExplainStage
  /**
   * Bounded excerpt of the clipboard snapshot. The full text stays in Rust: the
   * UI needs enough to recognise what is being sent, not a 20.000-character copy.
   */
  sourcePreview: string
  sourceChars: number
  previewTruncated: boolean
  /** Host and model, in words. Visible at every stage that can still send. */
  destination: string
  /** True when this destination has never been authorised. */
  firstUse: boolean
  trustedMode: boolean
  /** True once bytes left the machine for the current attempt. */
  transmitted: boolean
  result: ExplainResult | null
  failure: ExplainFailure | null
}

export interface QuickFlowSnapshot {
  /** null means Idle: a new flow may start. */
  active: QuickFlowKind | null
  capture: CaptureSnapshot
  explain: ExplainSnapshot
  /** Set when a gesture was refused because another flow owns the coordinator. */
  busyReason: string | null
}

/**
 * The collection an idea belongs to.
 *
 * `archived` travels with the name instead of being folded into it: archiving a
 * collection must not hide its ideas, so the association stays visible and
 * stays labelled until the user restores it or files the idea elsewhere
 * (AC-AAT-organize-02).
 */
export interface CollectionRef {
  id: string
  name: string
  archived: boolean
}

export interface CollectionSummary {
  id: string
  name: string
  status: 'active' | 'archived'
  /** Ideas filed under it, in every lifecycle state. */
  ideaCount: number
  createdAt: string
}

export interface TagSummary {
  name: string
  ideaCount: number
}

/** Everything the filter controls need to draw themselves. */
export interface LibraryFacets {
  collections: CollectionSummary[]
  tags: TagSummary[]
}

/**
 * What a list surface is asking for (AC-AAT-organize-01).
 *
 * `search` and `origins` are never null: Rust reads the object with serde
 * defaults, and a null in a non-optional field is a boundary rejection rather
 * than an empty filter.
 */
export interface IdeaFilter {
  search: string
  status: IdeaStatus | null
  origins: IdeaOrigin[]
  /** `all`, `none`, or a collection id. */
  collection: string | null
  tag: string | null
  /** Inclusive `YYYY-MM-DD` bounds, read as local days. */
  from: string | null
  to: string | null
}

export const EMPTY_FILTER: IdeaFilter = {
  search: '',
  status: null,
  origins: [],
  collection: null,
  tag: null,
  from: null,
  to: null,
}

/** True when nothing beyond the lifecycle state is narrowing the list. */
export function isFiltered(filter: IdeaFilter): boolean {
  return (
    filter.search.trim() !== '' ||
    filter.origins.length > 0 ||
    (filter.collection !== null && filter.collection !== COLLECTION_SCOPE.all) ||
    (filter.tag !== null && filter.tag.trim() !== '') ||
    filter.from !== null ||
    filter.to !== null
  )
}

/**
 * A proposal from the configured model (AC-AAT-organize-04).
 *
 * It is data, not an action: applying it goes through the same commands the
 * user would have used by hand, one field at a time.
 */
export interface OrganisationSuggestion {
  title: string | null
  collection: string | null
  tags: string[]
  /** True when the proposed collection already exists. */
  collectionExists: boolean
}

export interface IdeaSummary {
  id: string
  title: string
  snippet: string
  origin: IdeaOrigin
  status: IdeaStatus
  createdAt: string
  updatedAt: string
  tags: string[]
  collection: CollectionRef | null
  audioKept: boolean
}

export interface IdeaDetail {
  id: string
  title: string
  finalText: string
  /** Raw transcript for voice, captured clipboard text for clipboard ideas. */
  sourceText: string | null
  origin: IdeaOrigin
  status: IdeaStatus
  createdAt: string
  updatedAt: string
  tags: string[]
  collection: CollectionRef | null
  audioKept: boolean
  durationMs: number | null
  /** Provider and model, when the text was generated rather than spoken/typed. */
  generatedBy: string | null
  generatedAt: string | null
}

/** What an export wrote, in the terms the warning has to name (AC-AAT-data-03). */
export interface ExportOutcome {
  /** Absolute path of the package, so the user can find it. */
  path: string
  counts: { ideas: number; collections: number; audio: number }
  bytes: number
}

/** What a restore did (AC-AAT-data-04). */
export interface RestoreOutcome {
  ideasAdded: number
  /** Same id, same content: already here. */
  ideasIdentical: number
  /** Same id, different content. Never overwritten — reported. */
  conflicts: string[]
  collectionsAdded: number
  audioRestored: number
}

/** One piece of an explanation, in the order it must be heard. */
export interface SpeechSegment {
  index: number
  text: string
}

/** What speaking a text would involve (AC-AAT-speak-02). */
export interface SpeechPlan {
  segments: SpeechSegment[]
  voice: string
}

export type ProviderReadiness = 'ready' | 'not_ready' | 'degraded'

/** Whether a pinned asset is here and matches the manifest. */
export type AssetState = 'missing' | 'installed' | 'corrupted'

/**
 * One downloadable asset (AC-AAT-providers-03).
 *
 * `declaredBytes` and `origin` are what consent is given *about*, so they are
 * on screen before the button that starts a download. `localBytes` is what it
 * actually occupies here, which is a different question and the one a user
 * cleaning up disk space is asking.
 */
export interface ManagedAsset {
  id: string
  label: string
  state: AssetState
  declaredBytes: number
  localBytes: number
  license: string
  origin: string
}

/** Everything Settings shows for one provider (AC-AAT-providers-01). */
export interface ProviderDetail {
  id: 'stt' | 'llm' | 'tts'
  label: string
  readiness: ProviderReadiness
  detail: string
  destination: string
  language: string
  model: string
  localBytes: number
  lastError: string | null
  assets: ManagedAsset[]
  /** The exact text a test sends. Empty when the test is local. */
  testSample: string
}

export interface ProviderTestResult {
  ok: boolean
  message: string
  sample: string
}

/** Payload of the `models://progress` event. */
export interface AssetProgress {
  assetId: string
  receivedBytes: number
  declaredBytes: number
}

export interface ProviderStatus {
  id: 'stt' | 'llm' | 'tts'
  label: string
  readiness: ProviderReadiness
  /** Short pt-BR explanation shown next to the status dot. */
  detail: string
}

export interface AppSettings {
  captureHotkey: string
  explainHotkey: string
  microphoneName: string | null
  /** `system` follows Windows; the other two pin the theme. */
  theme: ThemePreference
}

export interface HotkeyRegistration {
  accelerator: string
  registered: boolean
  /** pt-BR reason when registration failed; tray always stays available. */
  conflictReason: string | null
}

/**
 * Everything the window may know about the external boundary.
 *
 * The API key is one boolean. Its value lives in the Windows Credential Manager
 * and has no representation here on purpose — a field for it would be a field
 * something could eventually log.
 */
export interface LlmStatus {
  providerLabel: string
  endpoint: string
  model: string
  /** Endpoint and model present and accepted by the URL policy. */
  configured: boolean
  hasKey: boolean
  /** Consent granted for exactly this destination, and still valid. */
  consentGranted: boolean
  /** Already reduced to "and the destination has not changed". */
  trustedMode: boolean
  /** Host and model, in words. */
  destination: string
}

export interface AppSnapshot {
  settings: AppSettings
  llm: LlmStatus
  providers: ProviderStatus[]
  hotkeys: HotkeyRegistration[]
  quickFlow: QuickFlowSnapshot
}

/**
 * Manual entry (AC-AAT-library-01).
 *
 * `title` is optional because the deterministic fallback lives in Rust, next to
 * the one voice and clipboard already use — three origins deriving titles three
 * ways is how a library starts looking like three libraries.
 */
export interface CreateIdeaRequest {
  title: string | null
  text: string
  /** Same ledger as Save: a double-click produces one idea, not two. */
  operationId: string
}

export interface SaveCaptureRequest {
  finalText: string
  keepAudio: boolean
  /** Copy & Save: the clipboard is only touched after persistence succeeds. */
  copyToClipboard: boolean
  /**
   * Idempotency key generated once per result card. Repeated Save clicks during
   * persistence collapse to a single idea (AC-AAT-experience-07).
   */
  operationId: string
}

export interface SaveOutcome {
  ideaId: string
  /** False when the same operationId had already been persisted. */
  created: boolean
  /** Always false for an explanation: its Save does not touch the clipboard. */
  clipboardUpdated: boolean
}

/** Payload of the `capture://level` event. */
export interface CaptureLevelEvent {
  elapsedMs: number
  level: number
}
