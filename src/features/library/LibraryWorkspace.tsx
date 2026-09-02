import { useState } from 'react'
import { LibraryFilters } from '../organize/Organization'
import type { IdeaFilter, IdeaStatus, IdeaSummary, LibraryFacets } from '../../lib/types'
import { LIMITS, isFiltered } from '../../lib/types'

/**
 * The library, the archive and the trash (CAP-AAT-library).
 *
 * One component for the three surfaces because they are one list with one set of
 * states. Three copies would drift: the empty state of the trash would stop
 * matching the empty state of the archive, and the search would eventually
 * behave differently in one of them.
 *
 * Every state AC-AAT-library-04 names is here and each one carries a way out:
 * loading, load failure, an empty surface, and a search that matched nothing.
 * "Nothing to see" without an action is a dead end, not a state.
 */

const ORIGIN_MARK = {
  voice: { mark: 'VO', className: 'origin-mark voice' },
  clipboard: { mark: 'CL', className: 'origin-mark clipboard' },
  manual: { mark: 'TX', className: 'origin-mark manual' },
} as const

interface SurfaceCopy {
  eyebrow: string
  heading: string
  lede: string
  emptyGlyph: string
  emptyHeading: string
  emptyBody: string
}

const SURFACE: Record<IdeaStatus, SurfaceCopy> = {
  active: {
    eyebrow: 'Memória local',
    heading: 'Biblioteca',
    lede: 'Tudo o que você falou, colou ou escreveu fica nesta máquina, com a origem visível.',
    emptyGlyph: '◑',
    emptyHeading: 'Sua memória começa com uma frase',
    emptyBody:
      'Capture uma ideia por voz, explique algo do clipboard ou escreva aqui mesmo.',
  },
  archived: {
    eyebrow: 'Fora do foco',
    heading: 'Arquivadas',
    lede: 'Ideias que saíram da biblioteca sem sair da máquina. Nada aqui foi apagado.',
    emptyGlyph: '□',
    emptyHeading: 'Nada arquivado',
    emptyBody: 'Arquivar tira uma ideia do foco e a mantém inteira, com coleção e tags.',
  },
  trashed: {
    eyebrow: 'Recuperável',
    heading: 'Lixeira',
    lede: 'Ideias na lixeira podem ser restauradas. A exclusão definitiva acontece só aqui, e é confirmada.',
    emptyGlyph: '×',
    emptyHeading: 'Lixeira vazia',
    emptyBody: 'O que você mover para cá continua restaurável até excluir definitivamente.',
  },
}

export interface LibraryWorkspaceProps {
  status: IdeaStatus
  ideas: IdeaSummary[]
  loading: boolean
  /** pt-BR sentence from the boundary; the surface offers a retry over it. */
  error: string | null
  /** The whole query, including the term. One object, one source of truth. */
  filter: IdeaFilter
  onFilterChange: (filter: IdeaFilter) => void
  facets: LibraryFacets
  onReload: () => void
  onOpenIdea: (id: string) => void
  onOpenCapture: () => void
  /** Rejects with a BridgeError message the caller surfaces as a notice. */
  onCreate: (title: string, text: string) => Promise<void>
}

export function LibraryWorkspace({
  status,
  ideas,
  loading,
  error,
  filter,
  onFilterChange,
  facets,
  onReload,
  onOpenIdea,
  onOpenCapture,
  onCreate,
}: LibraryWorkspaceProps) {
  const copy = SURFACE[status]
  const search = filter.search
  const narrowed = isFiltered(filter)

  return (
    <section className="view">
      <div className="view-head">
        <div>
          <div className="eyebrow">{copy.eyebrow}</div>
          <h1>{copy.heading}</h1>
          <p className="lede">{copy.lede}</p>
        </div>
        {status === 'active' ? (
          <button type="button" className="button record" onClick={onOpenCapture}>
            <span aria-hidden="true">●</span> Capturar ideia
          </button>
        ) : null}
      </div>

      <div className="library-layout">
        <div className="library-main">
          {/* `.library-main` is a card with `overflow: hidden` and no padding of
              its own: every direct child brings its own gutter. The search field
              is `flex: 1`, so it needs the strip the stylesheet already defines
              rather than sitting bare against the card border. */}
          <div className="search-strip">
            <label className="search-field">
              <span className="sr-only">Buscar em {copy.heading.toLowerCase()}</span>
              <input
                type="search"
                className="input"
                value={search}
                maxLength={LIMITS.searchMaxChars}
                placeholder="Buscar por título, texto, fonte ou tag"
                onChange={(event) => onFilterChange({ ...filter, search: event.target.value })}
                data-testid="library-search"
              />
            </label>
          </div>

          <LibraryFilters filter={filter} facets={facets} onChange={onFilterChange} />

          {status === 'active' ? <ManualEntry onCreate={onCreate} /> : null}

          <LibraryBody
            status={status}
            ideas={ideas}
            loading={loading}
            error={error}
            search={search}
            narrowed={narrowed}
            copy={copy}
            onReload={onReload}
            onOpenIdea={onOpenIdea}
            onOpenCapture={onOpenCapture}
            onClearFilters={() =>
              onFilterChange({
                ...filter,
                search: '',
                origins: [],
                collection: null,
                tag: null,
                from: null,
                to: null,
              })
            }
          />
        </div>

        <aside className="memory-index">
          <div className="index-panel">
            <h3>Índice da memória</h3>
            <div className="metric">
              <span>Nesta lista</span>
              <strong data-testid="library-count">{ideas.length}</strong>
            </div>
            <div className="metric">
              <span>Com áudio mantido</span>
              <strong>{ideas.filter((idea) => idea.audioKept).length}</strong>
            </div>
          </div>
        </aside>
      </div>
    </section>
  )
}

interface LibraryBodyProps {
  status: IdeaStatus
  ideas: IdeaSummary[]
  loading: boolean
  error: string | null
  search: string
  /** True when any filter — including the term — is narrowing the list. */
  narrowed: boolean
  copy: SurfaceCopy
  onReload: () => void
  onOpenIdea: (id: string) => void
  onOpenCapture: () => void
  onClearFilters: () => void
}

function LibraryBody({
  status,
  ideas,
  loading,
  error,
  search,
  narrowed,
  copy,
  onReload,
  onOpenIdea,
  onOpenCapture,
  onClearFilters,
}: LibraryBodyProps) {
  if (loading) {
    return (
      <div className="system-state" data-testid="library-loading">
        <div className="skeleton" aria-hidden="true">
          <div className="skeleton-line" />
          <div className="skeleton-line" />
          <div className="skeleton-line" />
        </div>
        <p className="sr-only" role="status">
          Carregando {copy.heading.toLowerCase()}
        </p>
      </div>
    )
  }

  if (error) {
    return (
      <div className="empty-state" data-testid="library-error">
        <div className="empty-inner">
          <div className="empty-glyph" aria-hidden="true">
            !
          </div>
          <h2>Esta lista não pôde ser lida</h2>
          <p role="alert">{error}</p>
          <div className="empty-actions">
            <button type="button" className="button primary" onClick={onReload}>
              Tentar novamente
            </button>
          </div>
        </div>
      </div>
    )
  }

  // A slice that matched nothing is a different state from an empty surface,
  // and its recovery is the one thing the user actually needs: the filters that
  // are hiding everything, and a way to drop them. The distinction covers every
  // filter, not just the term — a date range hiding the whole library must not
  // read as "you have no ideas" (AC-AAT-organize-01).
  if (ideas.length === 0 && narrowed) {
    return (
      <div className="empty-state" data-testid="library-no-results">
        <div className="empty-inner">
          <div className="empty-glyph" aria-hidden="true">
            ⌕
          </div>
          <h2>
            {search.trim() === ''
              ? 'Nada corresponde a estes filtros'
              : `Nada encontrado para “${search.trim()}”`}
          </h2>
          <p>
            A busca cobre título, texto final, fonte original e tags desta lista. Os
            filtros de origem, coleção, tag e data se somam a ela. Limpe-os para ver
            tudo de novo.
          </p>
          <div className="empty-actions">
            <button
              type="button"
              className="button"
              onClick={onClearFilters}
              data-testid="library-clear-search"
            >
              Limpar filtros
            </button>
          </div>
        </div>
      </div>
    )
  }

  if (ideas.length === 0) {
    return (
      <div className="empty-state" data-testid="library-empty">
        <div className="empty-inner">
          <div className="empty-glyph" aria-hidden="true">
            {copy.emptyGlyph}
          </div>
          <h2>{copy.emptyHeading}</h2>
          <p>{copy.emptyBody}</p>
          {status === 'active' ? (
            <div className="empty-actions">
              <button type="button" className="button record" onClick={onOpenCapture}>
                Capturar ideia
              </button>
            </div>
          ) : null}
        </div>
      </div>
    )
  }

  return (
    <ul className="idea-list" style={{ listStyle: 'none', margin: 0, padding: 0 }}>
      {ideas.map((idea) => {
        const origin = ORIGIN_MARK[idea.origin]
        return (
          <li key={idea.id}>
            <button
              type="button"
              className="idea-row"
              onClick={() => onOpenIdea(idea.id)}
              data-testid="idea-row"
            >
              <span className={origin.className} aria-hidden="true">
                {origin.mark}
              </span>
              <span style={{ minWidth: 0 }}>
                <span className="idea-title">
                  <strong>{idea.title}</strong>
                  <span className="idea-time">
                    {new Date(idea.createdAt).toLocaleString('pt-BR', {
                      dateStyle: 'short',
                      timeStyle: 'short',
                    })}
                  </span>
                </span>
                <span className="idea-snippet">{idea.snippet}</span>
                {idea.collection || idea.tags.length > 0 ? (
                  <span className="row-meta">
                    {idea.collection ? (
                      <span className={idea.collection.archived ? 'tag archived' : 'tag'}>
                        {idea.collection.archived
                          ? `${idea.collection.name} (arquivada)`
                          : idea.collection.name}
                      </span>
                    ) : null}
                    {idea.tags.map((tag) => (
                      <span className="tag" key={tag}>
                        {tag}
                      </span>
                    ))}
                  </span>
                ) : null}
              </span>
            </button>
          </li>
        )
      })}
    </ul>
  )
}

/**
 * Typed entry (AC-AAT-library-01).
 *
 * The title is optional: leaving it blank means "derive it", and the derivation
 * lives in Rust next to the one voice and clipboard use. The limits shown here
 * are the same constants Rust enforces — the field guides, the boundary decides.
 */
function ManualEntry({ onCreate }: { onCreate: (title: string, text: string) => Promise<void> }) {
  const [open, setOpen] = useState(false)
  const [title, setTitle] = useState('')
  const [text, setText] = useState('')
  const [saving, setSaving] = useState(false)

  if (!open) {
    return (
      <button
        type="button"
        className="button"
        onClick={() => setOpen(true)}
        data-testid="manual-open"
      >
        Escrever uma ideia
      </button>
    )
  }

  const submit = async () => {
    setSaving(true)
    try {
      await onCreate(title, text)
      setTitle('')
      setText('')
      setOpen(false)
    } finally {
      setSaving(false)
    }
  }

  return (
    <form
      className="manual-entry"
      data-testid="manual-entry"
      onSubmit={(event) => {
        event.preventDefault()
        void submit()
      }}
    >
      <label className="field">
        <span className="field-label">Título (opcional)</span>
        <input
          type="text"
          className="input"
          value={title}
          maxLength={LIMITS.titleMaxChars}
          onChange={(event) => setTitle(event.target.value)}
          data-testid="manual-title"
        />
      </label>
      <label className="field">
        <span className="field-label">Texto</span>
        <textarea
          className="input editor"
          rows={4}
          value={text}
          maxLength={LIMITS.ideaTextMaxChars}
          onChange={(event) => setText(event.target.value)}
          data-testid="manual-text"
        />
      </label>
      <div className="modal-actions">
        <button
          type="button"
          className="button"
          onClick={() => setOpen(false)}
          data-testid="manual-cancel"
        >
          Cancelar
        </button>
        <button
          type="submit"
          className="button primary"
          disabled={saving || text.trim() === ''}
          data-testid="manual-save"
        >
          {saving ? 'Salvando…' : 'Salvar ideia'}
        </button>
      </div>
    </form>
  )
}
