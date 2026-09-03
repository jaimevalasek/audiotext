import { useState } from 'react'
import type {
  CollectionSummary,
  IdeaDetail as IdeaDetailModel,
  IdeaFilter,
  IdeaOrigin,
  LibraryFacets,
  OrganisationSuggestion,
} from '../../lib/types'
import { COLLECTION_SCOPE, LIMITS, isFiltered } from '../../lib/types'

/**
 * Organisation (CAP-AAT-organize): filters, collections and the per-idea panel.
 *
 * Three components in one module because they are one capability seen from
 * three places — the list narrows by collection and tag, the collections
 * surface maintains them, and the detail is where an idea acquires them. Split
 * across three files, the vocabulary would drift: "sem coleção" in one and
 * "nenhuma" in another.
 *
 * Nothing here organises anything on its own. Every filter is opt-in, every
 * suggestion is a proposal the user applies field by field, and archiving a
 * collection never touches an idea (AC-AAT-organize-02, AC-AAT-organize-04).
 */

const ORIGIN_FILTERS: ReadonlyArray<{ value: IdeaOrigin; label: string }> = [
  { value: 'voice', label: 'Voz' },
  { value: 'clipboard', label: 'Clipboard' },
  { value: 'manual', label: 'Escrita' },
]

export interface LibraryFiltersProps {
  filter: IdeaFilter
  facets: LibraryFacets
  onChange: (filter: IdeaFilter) => void
}

/**
 * The filter bar over a list surface (AC-AAT-organize-01).
 *
 * Every control writes into one filter object and hands the whole thing back:
 * a control that owned its own piece of state would let the list be read with a
 * combination that was never on screen.
 */
export function LibraryFilters({ filter, facets, onChange }: LibraryFiltersProps) {
  const active = isFiltered(filter)

  const toggleOrigin = (origin: IdeaOrigin) => {
    const origins = filter.origins.includes(origin)
      ? filter.origins.filter((value) => value !== origin)
      : [...filter.origins, origin]
    onChange({ ...filter, origins })
  }

  return (
    <div className="filter-bar" data-testid="library-filters">
      <fieldset className="filter-group filter-origin">
        <legend className="field-label">Origem</legend>
        <div className="chip-row">
          {ORIGIN_FILTERS.map((origin) => {
            const pressed = filter.origins.includes(origin.value)
            return (
              <button
                key={origin.value}
                type="button"
                className={pressed ? 'chip pressed' : 'chip'}
                aria-pressed={pressed}
                onClick={() => toggleOrigin(origin.value)}
                data-testid={`filter-origin-${origin.value}`}
              >
                {origin.label}
              </button>
            )
          })}
        </div>
      </fieldset>

      <label className="field filter-group">
        <span className="field-label">Coleção</span>
        <select
          className="input"
          value={filter.collection ?? COLLECTION_SCOPE.all}
          onChange={(event) => onChange({ ...filter, collection: event.target.value })}
          data-testid="filter-collection"
        >
          <option value={COLLECTION_SCOPE.all}>Todas</option>
          <option value={COLLECTION_SCOPE.unassigned}>Sem coleção</option>
          {facets.collections.map((collection) => (
            <option key={collection.id} value={collection.id}>
              {collection.status === 'archived'
                ? `${collection.name} (arquivada)`
                : collection.name}
            </option>
          ))}
        </select>
      </label>

      <label className="field filter-group">
        <span className="field-label">Tag</span>
        <select
          className="input"
          value={filter.tag ?? ''}
          onChange={(event) =>
            onChange({ ...filter, tag: event.target.value === '' ? null : event.target.value })
          }
          data-testid="filter-tag"
        >
          <option value="">Todas</option>
          {facets.tags.map((tag) => (
            <option key={tag.name} value={tag.name}>
              {tag.name} ({tag.ideaCount})
            </option>
          ))}
        </select>
      </label>

      {/* One period, not two filters. Carried as two independent groups these
          two dates were the fifth control in a bar that fits four, so `Até`
          wrapped alone and left the rest of its line empty. Under one label,
          side by side, they cost one group and read as the range they were. */}
      <div
        className="field filter-group filter-period"
        role="group"
        aria-labelledby="filter-period-label"
      >
        <span className="field-label" id="filter-period-label">
          Período
        </span>
        <div className="period-row">
          <input
            type="date"
            className="input"
            aria-label="Início do período"
            value={filter.from ?? ''}
            onChange={(event) =>
              onChange({ ...filter, from: event.target.value === '' ? null : event.target.value })
            }
            data-testid="filter-from"
          />
          <span className="period-sep" aria-hidden="true">
            –
          </span>
          <input
            type="date"
            className="input"
            aria-label="Fim do período"
            value={filter.to ?? ''}
            onChange={(event) =>
              onChange({ ...filter, to: event.target.value === '' ? null : event.target.value })
            }
            data-testid="filter-to"
          />
        </div>
      </div>

      {active ? (
        <button
          type="button"
          className="button filter-clear"
          onClick={() =>
            onChange({
              ...filter,
              search: '',
              origins: [],
              collection: null,
              tag: null,
              from: null,
              to: null,
            })
          }
          data-testid="filter-clear"
        >
          Limpar filtros
        </button>
      ) : null}
    </div>
  )
}

export interface CollectionsWorkspaceProps {
  collections: CollectionSummary[]
  loading: boolean
  error: string | null
  onReload: () => void
  onCreate: (name: string) => Promise<void>
  onRename: (id: string, name: string) => Promise<void>
  onSetStatus: (id: string, status: 'active' | 'archived') => Promise<void>
  /** Opens the library filtered by this collection. */
  onOpenCollection: (id: string) => void
}

/** The Coleções surface (AC-AAT-organize-02). */
export function CollectionsWorkspace({
  collections,
  loading,
  error,
  onReload,
  onCreate,
  onRename,
  onSetStatus,
  onOpenCollection,
}: CollectionsWorkspaceProps) {
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [renaming, setRenaming] = useState<string | null>(null)
  const [draftName, setDraftName] = useState('')

  const run = async (action: () => Promise<void>) => {
    setBusy(true)
    try {
      await action()
    } finally {
      setBusy(false)
    }
  }

  const create = () =>
    run(async () => {
      await onCreate(name)
      setName('')
    })

  const rename = (id: string) =>
    run(async () => {
      await onRename(id, draftName)
      setRenaming(null)
    })

  const active = collections.filter((collection) => collection.status === 'active')
  const archived = collections.filter((collection) => collection.status === 'archived')

  return (
    <section className="view">
      <div className="view-head">
        <div>
          <div className="eyebrow">Organização opcional</div>
          <h1>Coleções</h1>
          <p className="lede">
            Uma coleção agrupa ideias sem esconder nenhuma. Arquivar uma coleção não
            arquiva nem apaga as ideias dela: elas continuam na biblioteca e continuam
            aparecendo na busca.
          </p>
        </div>
      </div>

      <form
        className="inline-form"
        onSubmit={(event) => {
          event.preventDefault()
          void create()
        }}
      >
        <label className="field" style={{ flex: 1 }}>
          <span className="field-label">Nova coleção</span>
          <input
            type="text"
            className="input"
            value={name}
            maxLength={LIMITS.collectionNameMaxChars}
            placeholder="Ex.: Produto, Financeiro, Pessoal"
            onChange={(event) => setName(event.target.value)}
            data-testid="collection-name"
          />
        </label>
        <button
          type="submit"
          className="button primary"
          disabled={busy || name.trim() === ''}
          data-testid="collection-create"
        >
          Criar coleção
        </button>
      </form>

      {loading ? (
        <div className="system-state">
          <div className="skeleton" aria-hidden="true">
            <div className="skeleton-line" />
            <div className="skeleton-line" />
          </div>
          <p className="sr-only" role="status">
            Carregando coleções
          </p>
        </div>
      ) : error ? (
        <div className="system-state">
          <div className="empty-inner">
            <div className="empty-glyph" aria-hidden="true">
              !
            </div>
            <h2>As coleções não puderam ser lidas</h2>
            <p role="alert" data-testid="collections-error">
              {error}
            </p>
            <div className="empty-actions">
              <button
                type="button"
                className="button primary"
                onClick={onReload}
                data-testid="collections-retry"
              >
                Tentar de novo
              </button>
            </div>
          </div>
        </div>
      ) : collections.length === 0 ? (
        <div className="system-state">
          <div className="empty-inner">
            <div className="empty-glyph" aria-hidden="true">
              ◇
            </div>
            <h2>Nenhuma coleção ainda</h2>
            <p>
              Coleções são opcionais. Crie uma acima quando um assunto começar a se
              repetir; nada some da biblioteca por não estar em nenhuma.
            </p>
          </div>
        </div>
      ) : (
        <>
          <CollectionGroup
            heading="Ativas"
            collections={active}
            emptyBody="Nenhuma coleção ativa."
            busy={busy}
            renaming={renaming}
            draftName={draftName}
            onDraftChange={setDraftName}
            onStartRename={(collection) => {
              setRenaming(collection.id)
              setDraftName(collection.name)
            }}
            onCancelRename={() => setRenaming(null)}
            onConfirmRename={(id) => void rename(id)}
            onSetStatus={(id, status) => void run(() => onSetStatus(id, status))}
            onOpenCollection={onOpenCollection}
          />
          {archived.length > 0 ? (
            <CollectionGroup
              heading="Arquivadas"
              collections={archived}
              emptyBody=""
              busy={busy}
              renaming={renaming}
              draftName={draftName}
              onDraftChange={setDraftName}
              onStartRename={(collection) => {
                setRenaming(collection.id)
                setDraftName(collection.name)
              }}
              onCancelRename={() => setRenaming(null)}
              onConfirmRename={(id) => void rename(id)}
              onSetStatus={(id, status) => void run(() => onSetStatus(id, status))}
              onOpenCollection={onOpenCollection}
            />
          ) : null}
        </>
      )}
    </section>
  )
}

interface CollectionGroupProps {
  heading: string
  collections: CollectionSummary[]
  emptyBody: string
  busy: boolean
  renaming: string | null
  draftName: string
  onDraftChange: (value: string) => void
  onStartRename: (collection: CollectionSummary) => void
  onCancelRename: () => void
  onConfirmRename: (id: string) => void
  onSetStatus: (id: string, status: 'active' | 'archived') => void
  onOpenCollection: (id: string) => void
}

function CollectionGroup({
  heading,
  collections,
  emptyBody,
  busy,
  renaming,
  draftName,
  onDraftChange,
  onStartRename,
  onCancelRename,
  onConfirmRename,
  onSetStatus,
  onOpenCollection,
}: CollectionGroupProps) {
  return (
    <section className="collection-group">
      <h2>{heading}</h2>
      {collections.length === 0 ? (
        emptyBody ? <p className="lede">{emptyBody}</p> : null
      ) : (
        <ul className="collection-list">
          {collections.map((collection) => (
            <li key={collection.id} className="collection-row" data-testid="collection-row">
              {renaming === collection.id ? (
                <>
                  <label className="field" style={{ flex: 1 }}>
                    <span className="sr-only">Novo nome da coleção</span>
                    <input
                      type="text"
                      className="input"
                      value={draftName}
                      maxLength={LIMITS.collectionNameMaxChars}
                      onChange={(event) => onDraftChange(event.target.value)}
                      data-testid="collection-rename-input"
                    />
                  </label>
                  <button
                    type="button"
                    className="button"
                    onClick={onCancelRename}
                    disabled={busy}
                    data-testid="collection-rename-cancel"
                  >
                    Cancelar
                  </button>
                  <button
                    type="button"
                    className="button primary"
                    onClick={() => onConfirmRename(collection.id)}
                    disabled={busy || draftName.trim() === ''}
                    data-testid="collection-rename-save"
                  >
                    Salvar nome
                  </button>
                </>
              ) : (
                <>
                  <button
                    type="button"
                    className="collection-name"
                    onClick={() => onOpenCollection(collection.id)}
                    data-testid="collection-open"
                  >
                    {collection.name}
                  </button>
                  <span className="collection-count">
                    {collection.ideaCount === 1
                      ? '1 ideia'
                      : `${collection.ideaCount} ideias`}
                  </span>
                  <button
                    type="button"
                    className="button"
                    onClick={() => onStartRename(collection)}
                    disabled={busy}
                    data-testid="collection-rename"
                  >
                    Renomear
                  </button>
                  {collection.status === 'active' ? (
                    <button
                      type="button"
                      className="button"
                      onClick={() => onSetStatus(collection.id, 'archived')}
                      disabled={busy}
                      data-testid="collection-archive"
                    >
                      Arquivar
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="button primary"
                      onClick={() => onSetStatus(collection.id, 'active')}
                      disabled={busy}
                      data-testid="collection-restore"
                    >
                      Restaurar
                    </button>
                  )}
                </>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

export interface IdeaOrganisationProps {
  idea: IdeaDetailModel
  collections: CollectionSummary[]
  /** Rejects with the boundary message; the caller turns it into a notice. */
  onSetCollection: (collectionId: string | null) => Promise<void>
  onSetTags: (tags: string[]) => Promise<void>
  onCreateCollection: (name: string) => Promise<CollectionSummary>
  /** Resolves with the proposal. Absent when no destination is authorised. */
  onSuggest: (() => Promise<OrganisationSuggestion>) | null
  /** Why the suggestion is unavailable, when it is. */
  suggestUnavailableReason: string
  onApplyTitle: (title: string) => Promise<void>
}

/**
 * Collection and tags of one idea, plus the opt-in suggestion
 * (AC-AAT-library-02, AC-AAT-organize-03, AC-AAT-organize-04).
 */
export function IdeaOrganisation({
  idea,
  collections,
  onSetCollection,
  onSetTags,
  onCreateCollection,
  onSuggest,
  suggestUnavailableReason,
  onApplyTitle,
}: IdeaOrganisationProps) {
  const [tagDraft, setTagDraft] = useState('')
  const [busy, setBusy] = useState(false)
  const [suggesting, setSuggesting] = useState(false)
  const [suggestion, setSuggestion] = useState<OrganisationSuggestion | null>(null)
  const [creatingCollection, setCreatingCollection] = useState(false)
  const [newCollection, setNewCollection] = useState('')

  const run = async (action: () => Promise<void>) => {
    setBusy(true)
    try {
      await action()
    } finally {
      setBusy(false)
    }
  }

  const addTag = (raw: string) => {
    const tag = raw.trim()
    if (tag === '') return
    if (idea.tags.some((existing) => existing.toLowerCase() === tag.toLowerCase())) {
      setTagDraft('')
      return
    }
    void run(async () => {
      await onSetTags([...idea.tags, tag])
      setTagDraft('')
    })
  }

  const removeTag = (tag: string) =>
    void run(() => onSetTags(idea.tags.filter((existing) => existing !== tag)))

  const atTagLimit = idea.tags.length >= LIMITS.tagsPerIdea

  // The idea's own collection stays selectable even once archived, so opening
  // the detail never silently moves it out of where the user filed it.
  const options = collections.filter(
    (collection) => collection.status === 'active' || collection.id === idea.collection?.id,
  )

  return (
    <div className="property-panel" data-testid="idea-organisation">
      <h3>Organização</h3>

      <label className="field">
        <span className="field-label">Coleção</span>
        <select
          className="input"
          value={idea.collection?.id ?? ''}
          disabled={busy}
          onChange={(event) => {
            const value = event.target.value
            if (value === '__new__') {
              setCreatingCollection(true)
              return
            }
            void run(() => onSetCollection(value === '' ? null : value))
          }}
          data-testid="idea-collection"
        >
          <option value="">Sem coleção</option>
          {options.map((collection) => (
            <option key={collection.id} value={collection.id}>
              {collection.status === 'archived'
                ? `${collection.name} (arquivada)`
                : collection.name}
            </option>
          ))}
          <option value="__new__">Criar nova coleção…</option>
        </select>
      </label>

      {idea.collection?.archived ? (
        <p className="hint" data-testid="idea-collection-archived">
          Esta coleção está arquivada. A ideia continua na biblioteca e continua
          aparecendo na busca; restaure a coleção ou escolha outra para mudar isso.
        </p>
      ) : null}

      {creatingCollection ? (
        <form
          className="inline-form"
          onSubmit={(event) => {
            event.preventDefault()
            void run(async () => {
              const created = await onCreateCollection(newCollection)
              await onSetCollection(created.id)
              setNewCollection('')
              setCreatingCollection(false)
            })
          }}
        >
          <label className="field" style={{ flex: 1 }}>
            <span className="sr-only">Nome da nova coleção</span>
            <input
              type="text"
              className="input"
              value={newCollection}
              maxLength={LIMITS.collectionNameMaxChars}
              placeholder="Nome da coleção"
              onChange={(event) => setNewCollection(event.target.value)}
              data-testid="idea-collection-new-name"
            />
          </label>
          <button
            type="button"
            className="button"
            onClick={() => {
              setCreatingCollection(false)
              setNewCollection('')
            }}
            disabled={busy}
          >
            Cancelar
          </button>
          <button
            type="submit"
            className="button primary"
            disabled={busy || newCollection.trim() === ''}
            data-testid="idea-collection-new-save"
          >
            Criar e usar
          </button>
        </form>
      ) : null}

      <div className="field">
        <span className="field-label">Tags</span>
        <ul className="chip-row" data-testid="idea-tags">
          {idea.tags.length === 0 ? (
            <li className="hint">Nenhuma tag ainda.</li>
          ) : (
            idea.tags.map((tag) => (
              <li key={tag} className="chip">
                <span>{tag}</span>
                <button
                  type="button"
                  className="chip-remove"
                  onClick={() => removeTag(tag)}
                  disabled={busy}
                  aria-label={`Remover a tag ${tag}`}
                  data-testid={`idea-tag-remove-${tag}`}
                >
                  ×
                </button>
              </li>
            ))
          )}
        </ul>
        <form
          className="inline-form"
          onSubmit={(event) => {
            event.preventDefault()
            addTag(tagDraft)
          }}
        >
          <label className="field" style={{ flex: 1 }}>
            <span className="sr-only">Nova tag</span>
            <input
              type="text"
              className="input"
              value={tagDraft}
              maxLength={LIMITS.tagNameMaxChars}
              placeholder={atTagLimit ? 'Limite de 12 tags atingido' : 'Adicionar tag'}
              disabled={busy || atTagLimit}
              onChange={(event) => setTagDraft(event.target.value)}
              data-testid="idea-tag-input"
            />
          </label>
          <button
            type="submit"
            className="button"
            disabled={busy || atTagLimit || tagDraft.trim() === ''}
            data-testid="idea-tag-add"
          >
            Adicionar
          </button>
        </form>
      </div>

      <div className="suggestion-block">
        <button
          type="button"
          className="button"
          disabled={busy || suggesting || onSuggest === null}
          onClick={() => {
            if (!onSuggest) return
            setSuggesting(true)
            void (async () => {
              try {
                setSuggestion(await onSuggest())
              } finally {
                setSuggesting(false)
              }
            })()
          }}
          data-testid="idea-suggest"
        >
          {suggesting ? 'Consultando o modelo…' : 'Sugerir organização'}
        </button>
        {onSuggest === null ? (
          <p className="hint" data-testid="idea-suggest-unavailable">
            {suggestUnavailableReason}
          </p>
        ) : (
          <p className="hint">
            Envia o título e um trecho desta ideia para o destino configurado. Nada é
            alterado sem você aplicar.
          </p>
        )}

        {suggestion ? (
          <SuggestionPanel
            suggestion={suggestion}
            busy={busy}
            onDismiss={() => setSuggestion(null)}
            onApplyTitle={(title) => void run(() => onApplyTitle(title))}
            onApplyCollection={(name) =>
              void run(async () => {
                const existing = collections.find(
                  (collection) => collection.name.toLowerCase() === name.toLowerCase(),
                )
                const target = existing ?? (await onCreateCollection(name))
                await onSetCollection(target.id)
              })
            }
            onApplyTags={(tags) =>
              void run(() => {
                const merged = [...idea.tags]
                for (const tag of tags) {
                  if (!merged.some((existing) => existing.toLowerCase() === tag.toLowerCase())) {
                    merged.push(tag)
                  }
                }
                return onSetTags(merged.slice(0, LIMITS.tagsPerIdea))
              })
            }
          />
        ) : null}
      </div>
    </div>
  )
}

interface SuggestionPanelProps {
  suggestion: OrganisationSuggestion
  busy: boolean
  onDismiss: () => void
  onApplyTitle: (title: string) => void
  onApplyCollection: (name: string) => void
  onApplyTags: (tags: string[]) => void
}

/**
 * The proposal, labelled as one (AC-AAT-organize-04).
 *
 * Each row applies on its own and nothing applies by itself. Dismissing is not
 * an "undo": nothing was written, so there is nothing to reverse — which is the
 * property that makes rejecting free.
 */
function SuggestionPanel({
  suggestion,
  busy,
  onDismiss,
  onApplyTitle,
  onApplyCollection,
  onApplyTags,
}: SuggestionPanelProps) {
  const empty =
    suggestion.title === null && suggestion.collection === null && suggestion.tags.length === 0

  return (
    <div className="suggestion-panel" data-testid="suggestion-panel">
      <p className="generated-label">
        Sugestão do modelo · nada foi alterado ainda
      </p>

      {empty ? (
        <p className="hint" data-testid="suggestion-empty">
          O modelo não propôs nada para esta ideia. Ela continua exatamente como estava.
        </p>
      ) : (
        <ul className="suggestion-list">
          {suggestion.title ? (
            <li className="suggestion-row">
              <span className="property-label">Título</span>
              <span data-testid="suggestion-title">{suggestion.title}</span>
              <button
                type="button"
                className="button"
                disabled={busy}
                onClick={() => onApplyTitle(suggestion.title as string)}
                data-testid="suggestion-apply-title"
              >
                Aplicar título
              </button>
            </li>
          ) : null}

          {suggestion.collection ? (
            <li className="suggestion-row">
              <span className="property-label">Coleção</span>
              <span data-testid="suggestion-collection">
                {suggestion.collection}
                {suggestion.collectionExists ? '' : ' (nova)'}
              </span>
              <button
                type="button"
                className="button"
                disabled={busy}
                onClick={() => onApplyCollection(suggestion.collection as string)}
                data-testid="suggestion-apply-collection"
              >
                {suggestion.collectionExists ? 'Usar coleção' : 'Criar e usar'}
              </button>
            </li>
          ) : null}

          {suggestion.tags.length > 0 ? (
            <li className="suggestion-row">
              <span className="property-label">Tags</span>
              <span data-testid="suggestion-tags">{suggestion.tags.join(', ')}</span>
              <button
                type="button"
                className="button"
                disabled={busy}
                onClick={() => onApplyTags(suggestion.tags)}
                data-testid="suggestion-apply-tags"
              >
                Adicionar tags
              </button>
            </li>
          ) : null}
        </ul>
      )}

      <button
        type="button"
        className="button"
        onClick={onDismiss}
        data-testid="suggestion-dismiss"
      >
        Descartar sugestão
      </button>
    </div>
  )
}
