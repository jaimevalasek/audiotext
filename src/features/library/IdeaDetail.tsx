import { useEffect, useRef, useState } from 'react'
import { IdeaOrganisation } from '../organize/Organization'
import type {
  CollectionSummary,
  IdeaDetail as IdeaDetailModel,
  IdeaStatus,
  OrganisationSuggestion,
} from '../../lib/types'
import { LIMITS } from '../../lib/types'

const ORIGIN_MARK: Record<IdeaDetailModel['origin'], { mark: string; className: string; label: string }> = {
  voice: { mark: 'VO', className: 'origin-mark voice', label: 'Voz' },
  clipboard: { mark: 'CL', className: 'origin-mark clipboard', label: 'Clipboard' },
  manual: { mark: 'TX', className: 'origin-mark manual', label: 'Texto manual' },
}

const STATUS_LABEL: Record<IdeaStatus, string> = {
  active: 'Na biblioteca',
  archived: 'Arquivada',
  trashed: 'Na lixeira',
}

function formatTimestamp(iso: string): string {
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return iso
  return date.toLocaleString('pt-BR', { dateStyle: 'short', timeStyle: 'short' })
}

function formatDuration(milliseconds: number): string {
  const total = Math.max(0, Math.floor(milliseconds / 1000))
  const minutes = String(Math.floor(total / 60)).padStart(2, '0')
  const seconds = String(total % 60).padStart(2, '0')
  return `${minutes}:${seconds}`
}

interface IdeaDetailProps {
  idea: IdeaDetailModel
  onBack: () => void
  /** Rejects with the boundary's message; the caller turns it into a notice. */
  onSave: (title: string, finalText: string) => Promise<void>
  onCopy: () => Promise<void>
  onSetStatus: (status: IdeaStatus) => Promise<void>
  onDelete: () => Promise<void>
  collections: CollectionSummary[]
  onSetCollection: (collectionId: string | null) => Promise<void>
  onSetTags: (tags: string[]) => Promise<void>
  onCreateCollection: (name: string) => Promise<CollectionSummary>
  /** Null when no destination is authorised for an external send. */
  onSuggest: (() => Promise<OrganisationSuggestion>) | null
  suggestUnavailableReason: string
  /** Reads the kept recording. Rejects when it is no longer on disk. */
  onLoadAudio: () => Promise<ArrayBuffer>
  /** Drops the kept recording without touching the text. */
  onRemoveAudio: () => Promise<void>
}

/**
 * Detail of one idea: provenance, editing and lifecycle (CAP-AAT-library).
 *
 * Two things are deliberate. The raw transcript and the clipboard source are
 * rendered but never editable — they are the record of what actually happened,
 * and the editable field is the user's account of it (AC-AAT-library-02). And
 * permanent deletion is reachable only from the trash, behind a confirmation
 * that says what is about to be lost, including the kept audio
 * (AC-AAT-library-03).
 */
export function IdeaDetail({
  idea,
  onBack,
  onSave,
  onCopy,
  onSetStatus,
  onDelete,
  collections,
  onSetCollection,
  onSetTags,
  onCreateCollection,
  onSuggest,
  suggestUnavailableReason,
  onLoadAudio,
  onRemoveAudio,
}: IdeaDetailProps) {
  const origin = ORIGIN_MARK[idea.origin]

  const [editing, setEditing] = useState(false)
  const [title, setTitle] = useState(idea.title)
  const [finalText, setFinalText] = useState(idea.finalText)
  const [busy, setBusy] = useState(false)
  const [confirmingDelete, setConfirmingDelete] = useState(false)

  const run = async (action: () => Promise<void>) => {
    setBusy(true)
    try {
      await action()
    } finally {
      setBusy(false)
    }
  }

  const startEditing = () => {
    // Seeded from the row every time editing opens, so a failed save followed by
    // a reopen never shows a stale draft as if it had been written.
    setTitle(idea.title)
    setFinalText(idea.finalText)
    setEditing(true)
  }

  const save = () =>
    run(async () => {
      await onSave(title, finalText)
      setEditing(false)
    })

  return (
    <section className="view">
      <div className="view-head">
        <div>
          <div className="eyebrow">{STATUS_LABEL[idea.status]}</div>
          <h1>{idea.title}</h1>
          {/* The privacy sentence has to follow the facts of this idea. A
              generated explanation *did* leave the machine, and repeating the
              local-only claim over it would be the app lying about its own
              boundary. */}
          <p className="lede">
            Guardada localmente em {formatTimestamp(idea.createdAt)}.{' '}
            {idea.generatedBy
              ? `O texto foi gerado por ${idea.generatedBy}; a fonte foi enviada a esse destino uma vez.`
              : 'Nada foi enviado para fora desta máquina.'}
          </p>
        </div>
        <button type="button" className="button" onClick={onBack}>
          Voltar à biblioteca
        </button>
      </div>

      <div className="detail-grid">
        <article className="document">
          <header className="document-head">
            {editing ? (
              <label className="field" style={{ width: '100%' }}>
                <span className="field-label">Título</span>
                <input
                  type="text"
                  className="input"
                  value={title}
                  maxLength={LIMITS.titleMaxChars}
                  onChange={(event) => setTitle(event.target.value)}
                  data-testid="edit-title"
                />
              </label>
            ) : (
              <h2 className="document-title" data-testid="idea-title">
                {idea.title}
              </h2>
            )}
          </header>

          <div className="document-body">
            {idea.generatedBy ? (
              <p className="generated-label" data-testid="idea-provenance">
                Texto gerado por {idea.generatedBy}
              </p>
            ) : null}

            {editing ? (
              <label className="field">
                <span className="field-label">Texto final</span>
                <textarea
                  className="input editor"
                  rows={10}
                  value={finalText}
                  maxLength={LIMITS.ideaTextMaxChars}
                  onChange={(event) => setFinalText(event.target.value)}
                  data-testid="edit-text"
                />
              </label>
            ) : (
              <p className="editor" style={{ whiteSpace: 'pre-wrap' }} data-testid="idea-text">
                {idea.finalText}
              </p>
            )}

            {idea.sourceText ? (
              <div
                className={
                  idea.origin === 'clipboard' ? 'source-block clipboard-source' : 'source-block'
                }
              >
                <small>
                  {idea.origin === 'clipboard'
                    ? 'Fonte do clipboard · somente leitura'
                    : 'Transcrição bruta · somente leitura'}
                </small>
                <p data-testid="idea-source">{idea.sourceText}</p>
              </div>
            ) : null}
          </div>

          <div className="modal-actions">
            {editing ? (
              <>
                <button
                  type="button"
                  className="button"
                  onClick={() => setEditing(false)}
                  disabled={busy}
                  data-testid="edit-cancel"
                >
                  Cancelar
                </button>
                <button
                  type="button"
                  className="button primary"
                  onClick={() => void save()}
                  disabled={busy || finalText.trim() === '' || title.trim() === ''}
                  data-testid="edit-save"
                >
                  {busy ? 'Salvando…' : 'Salvar alterações'}
                </button>
              </>
            ) : (
              <>
                <button
                  type="button"
                  className="button"
                  onClick={() => void run(onCopy)}
                  disabled={busy}
                  data-testid="idea-copy"
                >
                  Copiar texto
                </button>
                {idea.status === 'trashed' ? null : (
                  <button
                    type="button"
                    className="button primary"
                    onClick={startEditing}
                    data-testid="idea-edit"
                  >
                    Editar
                  </button>
                )}
              </>
            )}
          </div>
        </article>

        <aside className="detail-side">
          <div className="property-panel">
            <div className="property-row">
              <span className="property-label">Origem</span>
              <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                <span className={origin.className} aria-hidden="true">
                  {origin.mark}
                </span>
                {origin.label}
              </span>
            </div>
            <div className="property-row">
              <span className="property-label">Estado</span>
              <span data-testid="idea-status">{STATUS_LABEL[idea.status]}</span>
            </div>
            <div className="property-row">
              <span className="property-label">Criada</span>
              <span>{formatTimestamp(idea.createdAt)}</span>
            </div>
            <div className="property-row">
              <span className="property-label">Atualizada</span>
              <span data-testid="idea-updated">{formatTimestamp(idea.updatedAt)}</span>
            </div>
            {idea.durationMs === null ? null : (
              <div className="property-row">
                <span className="property-label">Duração</span>
                <span>{formatDuration(idea.durationMs)}</span>
              </div>
            )}
            {idea.generatedBy ? (
              <div className="property-row">
                <span className="property-label">Gerado por</span>
                <span data-testid="idea-generated-by">{idea.generatedBy}</span>
              </div>
            ) : null}
            <div className="property-row">
              <span className="property-label">Áudio</span>
              <span data-testid="idea-audio-state">
                {idea.audioKept ? 'Mantido nesta máquina' : 'Descartado após transcrever'}
              </span>
            </div>
          </div>

          {idea.audioKept ? (
            <SourceAudio
              onLoadAudio={onLoadAudio}
              onRemoveAudio={onRemoveAudio}
              removable={idea.status !== 'trashed'}
            />
          ) : null}

          {/* Editing organisation is not offered from the trash: an idea on its
              way out should not be acquiring a collection. Everything already
              on it stays visible in the list row. */}
          {idea.status === 'trashed' ? null : (
            <IdeaOrganisation
              idea={idea}
              collections={collections}
              onSetCollection={onSetCollection}
              onSetTags={onSetTags}
              onCreateCollection={onCreateCollection}
              onSuggest={onSuggest}
              suggestUnavailableReason={suggestUnavailableReason}
              onApplyTitle={(suggested) => onSave(suggested, idea.finalText)}
            />
          )}

          <div className="property-panel">
            <h3>Ciclo de vida</h3>
            {idea.status === 'active' ? (
              <button
                type="button"
                className="button"
                onClick={() => void run(() => onSetStatus('archived'))}
                disabled={busy}
                data-testid="idea-archive"
              >
                Arquivar
              </button>
            ) : null}
            {idea.status === 'active' || idea.status === 'archived' ? (
              <button
                type="button"
                className="button"
                onClick={() => void run(() => onSetStatus('trashed'))}
                disabled={busy}
                data-testid="idea-trash"
              >
                Mover para a lixeira
              </button>
            ) : null}
            {idea.status === 'archived' || idea.status === 'trashed' ? (
              <button
                type="button"
                className="button primary"
                onClick={() => void run(() => onSetStatus('active'))}
                disabled={busy}
                data-testid="idea-restore"
              >
                Restaurar para a biblioteca
              </button>
            ) : null}
            {idea.status === 'trashed' ? (
              <button
                type="button"
                className="button danger"
                onClick={() => setConfirmingDelete(true)}
                disabled={busy}
                data-testid="idea-delete"
              >
                Excluir definitivamente
              </button>
            ) : null}
          </div>
        </aside>
      </div>

      {confirmingDelete ? (
        <DeleteConfirm
          audioKept={idea.audioKept}
          busy={busy}
          onCancel={() => setConfirmingDelete(false)}
          onConfirm={() =>
            void run(async () => {
              await onDelete()
              setConfirmingDelete(false)
            })
          }
        />
      ) : null}
    </section>
  )
}

interface SourceAudioProps {
  onLoadAudio: () => Promise<ArrayBuffer>
  onRemoveAudio: () => Promise<void>
  removable: boolean
}

/**
 * The original recording of a voice idea (AC-AAT-data-06).
 *
 * The bytes are fetched on demand, not when the detail opens: a library of
 * kept recordings would otherwise read every one of them to render a page the
 * user is only reading. A failure degrades to a sentence — the text of the idea
 * is what matters and it is already on screen.
 */
function SourceAudio({ onLoadAudio, onRemoveAudio, removable }: SourceAudioProps) {
  const [source, setSource] = useState<string | null>(null)
  const [loading, setLoading] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  const [confirmingRemoval, setConfirmingRemoval] = useState(false)
  const audioRef = useRef<HTMLAudioElement | null>(null)

  // The object URL is a handle to bytes held in the page. Releasing it on
  // unmount is what keeps a session of browsing the library from accumulating
  // every recording it ever showed.
  useEffect(() => {
    return () => {
      if (source) URL.revokeObjectURL(source)
    }
  }, [source])

  const load = async () => {
    setLoading(true)
    setFailure(null)
    try {
      const bytes = await onLoadAudio()
      setSource(URL.createObjectURL(new Blob([bytes], { type: 'audio/wav' })))
    } catch (error) {
      setFailure(
        error instanceof Error
          ? error.message
          : 'O áudio desta ideia não pôde ser lido agora.',
      )
    } finally {
      setLoading(false)
    }
  }

  return (
    <div className="property-panel" data-testid="idea-audio-panel">
      <h3>Áudio original</h3>

      {source === null ? (
        <button
          type="button"
          className="button"
          onClick={() => void load()}
          disabled={loading}
          data-testid="audio-load"
        >
          {loading ? 'Carregando…' : 'Ouvir o áudio original'}
        </button>
      ) : (
        <>
          {/* The native control carries play, pause, stop-by-seek and a
              position, all keyboard reachable, with an accessible name. */}
          <audio
            ref={audioRef}
            className="audio-player"
            src={source}
            controls
            preload="metadata"
            aria-label="Áudio original desta ideia"
            data-testid="audio-player"
          />
          <button
            type="button"
            className="button"
            onClick={() => {
              const element = audioRef.current
              if (!element) return
              element.pause()
              element.currentTime = 0
            }}
            data-testid="audio-stop"
          >
            Parar e voltar ao início
          </button>
        </>
      )}

      {failure ? (
        <p className="error-note" role="alert" data-testid="audio-failure">
          {failure} O texto desta ideia continua intacto.
        </p>
      ) : null}

      {removable ? (
        <button
          type="button"
          className="button danger"
          onClick={() => setConfirmingRemoval(true)}
          data-testid="audio-remove"
        >
          Apagar só o áudio
        </button>
      ) : null}

      {confirmingRemoval ? (
        <div className="modal-backdrop">
          <div
            className="modal"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby="audio-remove-title"
            data-testid="audio-remove-confirm"
          >
            <div className="modal-content">
              <h2 id="audio-remove-title">Apagar o áudio desta ideia?</h2>
              <p className="lede">
                O arquivo de áudio é removido desta máquina agora. O texto, a
                transcrição bruta e tudo o mais nesta ideia continuam como estão.
              </p>
            </div>
            <div className="modal-actions">
              <button
                type="button"
                className="button"
                onClick={() => setConfirmingRemoval(false)}
                data-testid="audio-remove-cancel"
              >
                Manter o áudio
              </button>
              <button
                type="button"
                className="button danger"
                onClick={() =>
                  void (async () => {
                    await onRemoveAudio()
                    setConfirmingRemoval(false)
                  })()
                }
                data-testid="audio-remove-accept"
              >
                Apagar o áudio
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  )
}

interface DeleteConfirmProps {
  audioKept: boolean
  busy: boolean
  onCancel: () => void
  onConfirm: () => void
}

/**
 * The confirmation AC-AAT-library-03 requires.
 *
 * It names what goes: the text, the relations, and the kept audio when there is
 * one. A dialog that says "tem certeza?" makes the user guess what they are
 * agreeing to.
 */
function DeleteConfirm({ audioKept, busy, onCancel, onConfirm }: DeleteConfirmProps) {
  return (
    <div className="modal-backdrop">
      <div
        className="modal"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="delete-confirm-title"
        data-testid="delete-confirm"
      >
        <div className="modal-content">
          <h2 id="delete-confirm-title">Excluir esta ideia definitivamente?</h2>
          <p className="lede">
            O texto e as associações com coleção e tags são apagados desta máquina
            {audioKept ? ', junto com o áudio mantido desta ideia' : ''}. Isto não tem
            volta e não passa pela lixeira de novo.
          </p>
        </div>
        <div className="modal-actions">
          <button
            type="button"
            className="button"
            onClick={onCancel}
            disabled={busy}
            data-testid="delete-cancel"
          >
            Manter a ideia
          </button>
          <button
            type="button"
            className="button danger"
            onClick={onConfirm}
            disabled={busy}
            data-testid="delete-confirm-accept"
          >
            {busy ? 'Excluindo…' : 'Excluir definitivamente'}
          </button>
        </div>
      </div>
    </div>
  )
}
