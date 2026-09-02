import { describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { LibraryWorkspace, type LibraryWorkspaceProps } from './LibraryWorkspace'
import { IdeaDetail } from './IdeaDetail'
import type { IdeaDetail as IdeaDetailModel, IdeaSummary } from '../../lib/types'
import { EMPTY_FILTER } from '../../lib/types'

/**
 * CAP-AAT-library, window side.
 *
 * These are prop-driven components on purpose: the boundary is exercised for
 * real in `src-tauri/tests/library_lifecycle.rs`, so what is worth asserting
 * here is the part only the window owns — which state is shown, which action it
 * offers as the way out, and which control is absent when it must not exist.
 */

const IDEA: IdeaSummary = {
  id: 'idea-1',
  title: 'Ideia falada',
  snippet: 'um resumo curto do texto',
  origin: 'voice',
  status: 'active',
  createdAt: '2026-08-10T12:00:00Z',
  updatedAt: '2026-08-10T12:00:00Z',
  tags: ['urgente'],
  collection: { id: 'col-1', name: 'Produto', archived: false },
  audioKept: true,
}

function workspace(overrides: Partial<LibraryWorkspaceProps> = {}) {
  const props: LibraryWorkspaceProps = {
    status: 'active',
    ideas: [IDEA],
    loading: false,
    error: null,
    filter: EMPTY_FILTER,
    onFilterChange: vi.fn(),
    facets: { collections: [], tags: [] },
    onReload: vi.fn(),
    onOpenIdea: vi.fn(),
    onOpenCapture: vi.fn(),
    onCreate: vi.fn(async () => {}),
    ...overrides,
  }
  return { props, ...render(<LibraryWorkspace {...props} />) }
}

// AC-AAT-library-04: every declared state — loading, load failure, an empty
// surface and a search that matched nothing — with the action that leads out of
// it. A state without a way out is a dead end, not a state.
describe('LibraryWorkspace states (AC-AAT-library-04)', () => {
  it('shows a skeleton while the list is being read', () => {
    workspace({ loading: true })
    expect(screen.getByTestId('library-loading')).toBeInTheDocument()
    expect(screen.queryByTestId('idea-row')).not.toBeInTheDocument()
  })

  it('offers a retry over a list that could not be read', async () => {
    const onReload = vi.fn()
    workspace({ error: 'O banco local não respondeu.', ideas: [], onReload })

    expect(screen.getByTestId('library-error')).toBeInTheDocument()
    expect(screen.getByRole('alert')).toHaveTextContent('O banco local não respondeu.')

    await userEvent.click(screen.getByRole('button', { name: 'Tentar novamente' }))
    expect(onReload).toHaveBeenCalledOnce()
  })

  it('distinguishes an empty surface from a search that found nothing', async () => {
    const onFilterChange = vi.fn()
    const { unmount } = workspace({
      ideas: [],
      filter: { ...EMPTY_FILTER, search: 'relatório' },
      onFilterChange,
    })

    // A filtered-out list must name the term and offer to drop it, otherwise the
    // user is looking at an empty library that is not empty.
    const noResults = screen.getByTestId('library-no-results')
    expect(noResults).toHaveTextContent('relatório')
    await userEvent.click(screen.getByTestId('library-clear-search'))
    expect(onFilterChange).toHaveBeenCalledWith(EMPTY_FILTER)

    unmount()
    workspace({ ideas: [] })
    expect(screen.getByTestId('library-empty')).toBeInTheDocument()
    expect(screen.queryByTestId('library-no-results')).not.toBeInTheDocument()
  })

  /// A date range or a collection can hide the whole library without a term
  /// being typed. Reading that as "you have no ideas" is the failure this
  /// distinguishes (AC-AAT-organize-01).
  it('treats a filter with no term as a narrowed slice, not an empty library', () => {
    workspace({
      ideas: [],
      filter: { ...EMPTY_FILTER, origins: ['voice'], from: '2026-01-01' },
    })

    const noResults = screen.getByTestId('library-no-results')
    expect(noResults).toHaveTextContent('Nada corresponde a estes filtros')
    expect(screen.queryByTestId('library-empty')).not.toBeInTheDocument()
  })

  it('says what each empty surface means instead of reusing one sentence', () => {
    const { unmount } = workspace({ ideas: [], status: 'trashed' })
    expect(screen.getByTestId('library-empty')).toHaveTextContent('Lixeira vazia')
    unmount()

    workspace({ ideas: [], status: 'archived' })
    expect(screen.getByTestId('library-empty')).toHaveTextContent('Nada arquivado')
  })
})

describe('LibraryWorkspace listing', () => {
  it('opens the idea the row stands for', async () => {
    const onOpenIdea = vi.fn()
    workspace({ onOpenIdea })

    await userEvent.click(screen.getByTestId('idea-row'))
    expect(onOpenIdea).toHaveBeenCalledWith('idea-1')
  })

  it('shows the collection and the tags of a row', () => {
    workspace()
    expect(screen.getByText('Produto')).toBeInTheDocument()
    expect(screen.getByText('urgente')).toBeInTheDocument()
  })

  /// AC-AAT-organize-02: an archived collection keeps its ideas listed, and the
  /// row says the association is archived rather than dropping it.
  it('marks a row whose collection is archived without hiding the row', () => {
    workspace({
      ideas: [{ ...IDEA, collection: { id: 'col-1', name: 'Produto', archived: true } }],
    })
    expect(screen.getByTestId('idea-row')).toBeInTheDocument()
    expect(screen.getByText('Produto (arquivada)')).toBeInTheDocument()
  })

  it('reports the search term upwards instead of filtering locally', async () => {
    const onFilterChange = vi.fn()
    workspace({ onFilterChange })

    await userEvent.type(screen.getByTestId('library-search'), 'a')
    // Filtering belongs to the SQL query, not to this component: a local filter
    // would silently disagree with what Rust considers a match.
    expect(onFilterChange).toHaveBeenCalledWith({ ...EMPTY_FILTER, search: 'a' })
  })
})

describe('Manual entry (AC-AAT-library-01)', () => {
  it('creates an idea with an optional title', async () => {
    const onCreate = vi.fn(async () => {})
    workspace({ onCreate })

    await userEvent.click(screen.getByTestId('manual-open'))
    await userEvent.type(screen.getByTestId('manual-title'), 'Título')
    await userEvent.type(screen.getByTestId('manual-text'), 'texto escrito à mão')
    await userEvent.click(screen.getByTestId('manual-save'))

    expect(onCreate).toHaveBeenCalledWith('Título', 'texto escrito à mão')
    // The form closes on success, so a second click cannot resubmit the same text.
    await waitFor(() => expect(screen.queryByTestId('manual-entry')).not.toBeInTheDocument())
  })

  it('refuses to submit without text', async () => {
    const onCreate = vi.fn(async () => {})
    workspace({ onCreate })

    await userEvent.click(screen.getByTestId('manual-open'))
    await userEvent.type(screen.getByTestId('manual-title'), 'Só título')
    expect(screen.getByTestId('manual-save')).toBeDisabled()

    await userEvent.type(screen.getByTestId('manual-text'), '   ')
    expect(screen.getByTestId('manual-save')).toBeDisabled()
    expect(onCreate).not.toHaveBeenCalled()
  })

  it('is not offered in the archive or the trash', () => {
    const { unmount } = workspace({ status: 'archived' })
    expect(screen.queryByTestId('manual-open')).not.toBeInTheDocument()
    unmount()

    workspace({ status: 'trashed' })
    expect(screen.queryByTestId('manual-open')).not.toBeInTheDocument()
  })
})

// ---------------------------------------------------------------------------
// Detail: editing and lifecycle
// ---------------------------------------------------------------------------

const DETAIL: IdeaDetailModel = {
  id: 'idea-1',
  title: 'Ideia falada',
  finalText: 'texto final editável',
  sourceText: 'transcricao bruta do que foi dito',
  origin: 'voice',
  status: 'active',
  createdAt: '2026-08-10T12:00:00Z',
  updatedAt: '2026-08-10T12:05:00Z',
  tags: [],
  collection: null,
  audioKept: true,
  durationMs: 18_000,
  generatedBy: null,
  generatedAt: null,
}

function detail(overrides: Partial<IdeaDetailModel> = {}, handlers: Partial<{
  onSave: (title: string, finalText: string) => Promise<void>
  onCopy: () => Promise<void>
  onSetStatus: (status: IdeaDetailModel['status']) => Promise<void>
  onDelete: () => Promise<void>
  onLoadAudio: () => Promise<ArrayBuffer>
  onRemoveAudio: () => Promise<void>
}> = {}) {
  const props = {
    idea: { ...DETAIL, ...overrides },
    onBack: vi.fn(),
    onSave: handlers.onSave ?? vi.fn(async () => {}),
    onCopy: handlers.onCopy ?? vi.fn(async () => {}),
    onSetStatus: handlers.onSetStatus ?? vi.fn(async () => {}),
    onDelete: handlers.onDelete ?? vi.fn(async () => {}),
    collections: [],
    onSetCollection: vi.fn(async () => {}),
    onSetTags: vi.fn(async () => {}),
    onCreateCollection: vi.fn(async () => ({
      id: 'col-new',
      name: 'Nova',
      status: 'active' as const,
      ideaCount: 0,
      createdAt: '2026-08-13T12:00:00Z',
    })),
    onSuggest: null,
    suggestUnavailableReason: 'Configure um destino de linguagem para pedir sugestões.',
    onLoadAudio: handlers.onLoadAudio ?? vi.fn(async () => new ArrayBuffer(8)),
    onRemoveAudio: handlers.onRemoveAudio ?? vi.fn(async () => {}),
  }
  return { props, ...render(<IdeaDetail {...props} />) }
}

describe('IdeaDetail editing (AC-AAT-library-02)', () => {
  it('edits title and final text and leaves the raw transcript alone', async () => {
    const onSave = vi.fn(async () => {})
    detail({}, { onSave })

    await userEvent.click(screen.getByTestId('idea-edit'))
    const text = screen.getByTestId('edit-text')
    await userEvent.clear(text)
    await userEvent.type(text, 'texto reescrito')
    await userEvent.click(screen.getByTestId('edit-save'))

    expect(onSave).toHaveBeenCalledWith('Ideia falada', 'texto reescrito')
    // The transcript is rendered throughout and never becomes a field: there is
    // no input that could carry it back to Rust.
    expect(screen.getByTestId('idea-source')).toHaveTextContent(
      'transcricao bruta do que foi dito',
    )
  })

  it('will not save an empty title or an empty text', async () => {
    const onSave = vi.fn(async () => {})
    detail({}, { onSave })

    await userEvent.click(screen.getByTestId('idea-edit'))
    await userEvent.clear(screen.getByTestId('edit-text'))
    expect(screen.getByTestId('edit-save')).toBeDisabled()

    await userEvent.type(screen.getByTestId('edit-text'), 'algo')
    await userEvent.clear(screen.getByTestId('edit-title'))
    expect(screen.getByTestId('edit-save')).toBeDisabled()
    expect(onSave).not.toHaveBeenCalled()
  })

  it('copies through the boundary rather than touching the clipboard itself', async () => {
    const onCopy = vi.fn(async () => {})
    detail({}, { onCopy })

    await userEvent.click(screen.getByTestId('idea-copy'))
    expect(onCopy).toHaveBeenCalledOnce()
  })
})

describe('IdeaDetail lifecycle (AC-AAT-library-03)', () => {
  it('offers archive and trash for an active idea, and no deletion', () => {
    detail({ status: 'active' })
    expect(screen.getByTestId('idea-archive')).toBeInTheDocument()
    expect(screen.getByTestId('idea-trash')).toBeInTheDocument()
    expect(screen.queryByTestId('idea-restore')).not.toBeInTheDocument()
    // Permanent deletion is reachable only from the trash, in the window as well
    // as in Rust.
    expect(screen.queryByTestId('idea-delete')).not.toBeInTheDocument()
  })

  it('offers restore for an archived idea', async () => {
    const onSetStatus = vi.fn(async () => {})
    detail({ status: 'archived' }, { onSetStatus })

    expect(screen.queryByTestId('idea-archive')).not.toBeInTheDocument()
    await userEvent.click(screen.getByTestId('idea-restore'))
    expect(onSetStatus).toHaveBeenCalledWith('active')
  })

  it('does not offer editing from the trash', () => {
    detail({ status: 'trashed' })
    expect(screen.queryByTestId('idea-edit')).not.toBeInTheDocument()
    expect(screen.getByTestId('idea-restore')).toBeInTheDocument()
    expect(screen.getByTestId('idea-delete')).toBeInTheDocument()
  })

  it('confirms permanent deletion and names the audio it will take', async () => {
    const onDelete = vi.fn(async () => {})
    detail({ status: 'trashed', audioKept: true }, { onDelete })

    await userEvent.click(screen.getByTestId('idea-delete'))
    const dialog = screen.getByTestId('delete-confirm')
    expect(dialog).toHaveAttribute('role', 'alertdialog')
    expect(dialog).toHaveTextContent('áudio mantido')
    expect(onDelete).not.toHaveBeenCalled()

    await userEvent.click(screen.getByTestId('delete-confirm-accept'))
    expect(onDelete).toHaveBeenCalledOnce()
  })

  it('keeps the idea when the confirmation is declined', async () => {
    const onDelete = vi.fn(async () => {})
    detail({ status: 'trashed' }, { onDelete })

    await userEvent.click(screen.getByTestId('idea-delete'))
    await userEvent.click(screen.getByTestId('delete-cancel'))

    expect(onDelete).not.toHaveBeenCalled()
    await waitFor(() =>
      expect(screen.queryByTestId('delete-confirm')).not.toBeInTheDocument(),
    )
  })

  it('does not promise a deletion dialog for an idea without kept audio', async () => {
    detail({ status: 'trashed', audioKept: false })
    await userEvent.click(screen.getByTestId('idea-delete'))
    expect(screen.getByTestId('delete-confirm')).not.toHaveTextContent('áudio mantido')
  })
})

describe('Kept audio in the detail (AC-AAT-data-06)', () => {
  it('offers the original recording only for an idea that kept one', () => {
    const { unmount } = detail({ audioKept: false })
    expect(screen.queryByTestId('idea-audio-panel')).not.toBeInTheDocument()
    unmount()

    detail({ audioKept: true })
    expect(screen.getByTestId('idea-audio-panel')).toBeInTheDocument()
  })

  // Reading the bytes on demand is what keeps opening a library of recordings
  // from loading every one of them.
  it('reads the bytes only when the user asks to listen', async () => {
    const onLoadAudio = vi.fn(async () => new ArrayBuffer(16))
    detail({ audioKept: true }, { onLoadAudio })

    expect(onLoadAudio).not.toHaveBeenCalled()
    await userEvent.click(screen.getByTestId('audio-load'))

    await waitFor(() => expect(screen.getByTestId('audio-player')).toBeInTheDocument())
    expect(onLoadAudio).toHaveBeenCalledOnce()
    // The control has an accessible name, and stopping is offered explicitly
    // because the native control only pauses.
    expect(screen.getByTestId('audio-player')).toHaveAttribute(
      'aria-label',
      'Áudio original desta ideia',
    )
    expect(screen.getByTestId('audio-stop')).toBeInTheDocument()
  })

  // The text is what matters and it is already on screen: audio that cannot be
  // read degrades to a sentence, never to a broken detail.
  it('degrades to a message when the recording cannot be read', async () => {
    detail(
      { audioKept: true },
      {
        onLoadAudio: vi.fn(async () => {
          throw new Error('O áudio desta ideia não está mais nesta máquina.')
        }),
      },
    )

    await userEvent.click(screen.getByTestId('audio-load'))

    const failure = await screen.findByTestId('audio-failure')
    expect(failure).toHaveAttribute('role', 'alert')
    expect(failure).toHaveTextContent('não está mais nesta máquina')
    expect(failure).toHaveTextContent('texto desta ideia continua intacto')
    expect(screen.getByTestId('idea-text')).toBeInTheDocument()
  })

  it('confirms before dropping the recording and says the text stays', async () => {
    const onRemoveAudio = vi.fn(async () => {})
    detail({ audioKept: true }, { onRemoveAudio })

    await userEvent.click(screen.getByTestId('audio-remove'))
    const dialog = screen.getByTestId('audio-remove-confirm')
    expect(dialog).toHaveAttribute('role', 'alertdialog')
    expect(dialog).toHaveTextContent('O texto, a transcrição bruta')
    expect(onRemoveAudio).not.toHaveBeenCalled()

    await userEvent.click(screen.getByTestId('audio-remove-accept'))
    expect(onRemoveAudio).toHaveBeenCalledOnce()
  })

  it('does not offer to drop the recording from the trash', () => {
    detail({ audioKept: true, status: 'trashed' })
    expect(screen.getByTestId('idea-audio-panel')).toBeInTheDocument()
    expect(screen.queryByTestId('audio-remove')).not.toBeInTheDocument()
  })
})
