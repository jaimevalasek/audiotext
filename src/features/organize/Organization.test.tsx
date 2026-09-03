import { describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import {
  CollectionsWorkspace,
  IdeaOrganisation,
  LibraryFilters,
  type CollectionsWorkspaceProps,
  type IdeaOrganisationProps,
  type LibraryFiltersProps,
} from './Organization'
import type { CollectionSummary, IdeaDetail } from '../../lib/types'
import { EMPTY_FILTER } from '../../lib/types'

/**
 * CAP-AAT-organize, window side.
 *
 * Prop-driven, like the library suite: the queries and the lifecycle rules are
 * exercised for real in `src-tauri/tests/organization.rs`. What only the window
 * owns is which control exists, what a suggestion is allowed to do before the
 * user accepts it, and whether an archived collection is still visible.
 */

const COLLECTIONS: CollectionSummary[] = [
  {
    id: 'col-1',
    name: 'Produto',
    status: 'active',
    ideaCount: 3,
    createdAt: '2026-08-01T12:00:00Z',
  },
  {
    id: 'col-2',
    name: 'Antigo',
    status: 'archived',
    ideaCount: 1,
    createdAt: '2026-07-01T12:00:00Z',
  },
]

function filters(overrides: Partial<LibraryFiltersProps> = {}) {
  const props: LibraryFiltersProps = {
    filter: EMPTY_FILTER,
    facets: { collections: COLLECTIONS, tags: [{ name: 'fiscal', ideaCount: 2 }] },
    onChange: vi.fn(),
    ...overrides,
  }
  return { props, ...render(<LibraryFilters {...props} />) }
}

describe('LibraryFilters (AC-AAT-organize-01)', () => {
  it('reports every control through one filter object', async () => {
    const onChange = vi.fn()
    const user = userEvent.setup()
    filters({ onChange })

    await user.click(screen.getByTestId('filter-origin-voice'))
    expect(onChange).toHaveBeenLastCalledWith({ ...EMPTY_FILTER, origins: ['voice'] })

    await user.selectOptions(screen.getByTestId('filter-collection'), 'col-1')
    expect(onChange).toHaveBeenLastCalledWith({ ...EMPTY_FILTER, collection: 'col-1' })

    await user.selectOptions(screen.getByTestId('filter-tag'), 'fiscal')
    expect(onChange).toHaveBeenLastCalledWith({ ...EMPTY_FILTER, tag: 'fiscal' })
  })

  it('toggles an origin off without dropping the others', async () => {
    const onChange = vi.fn()
    const user = userEvent.setup()
    filters({
      filter: { ...EMPTY_FILTER, origins: ['voice', 'manual'] },
      onChange,
    })

    await user.click(screen.getByTestId('filter-origin-voice'))
    expect(onChange).toHaveBeenLastCalledWith({ ...EMPTY_FILTER, origins: ['manual'] })
  })

  it('states which origins are on for a screen reader, not only by colour', () => {
    filters({ filter: { ...EMPTY_FILTER, origins: ['clipboard'] } })
    expect(screen.getByTestId('filter-origin-clipboard')).toHaveAttribute('aria-pressed', 'true')
    expect(screen.getByTestId('filter-origin-voice')).toHaveAttribute('aria-pressed', 'false')
  })

  it('offers the clear action only while something is narrowing the list', async () => {
    const onChange = vi.fn()
    const { unmount } = filters()
    expect(screen.queryByTestId('filter-clear')).not.toBeInTheDocument()
    unmount()

    filters({ filter: { ...EMPTY_FILTER, tag: 'fiscal' }, onChange })
    await userEvent.setup().click(screen.getByTestId('filter-clear'))
    expect(onChange).toHaveBeenCalledWith(EMPTY_FILTER)
  })

  // The two dates were separate groups until the bar could not fit five, and
  // one of them wrapped to a line of its own. Merged, they must still be two
  // addressable fields writing into the same filter, and each must still say
  // which end of the range it is when the shared label is the only text.
  it('carries the period as one group of two independently named dates', async () => {
    const onChange = vi.fn()
    const user = userEvent.setup()
    filters({ onChange })

    const period = screen.getByRole('group', { name: 'Período' })
    expect(period).toContainElement(screen.getByTestId('filter-from'))
    expect(period).toContainElement(screen.getByTestId('filter-to'))

    expect(screen.getByTestId('filter-from')).toHaveAccessibleName('Início do período')
    expect(screen.getByTestId('filter-to')).toHaveAccessibleName('Fim do período')

    await user.type(screen.getByTestId('filter-from'), '2026-08-01')
    expect(onChange).toHaveBeenLastCalledWith({ ...EMPTY_FILTER, from: '2026-08-01' })

    await user.type(screen.getByTestId('filter-to'), '2026-08-31')
    expect(onChange).toHaveBeenLastCalledWith({ ...EMPTY_FILTER, to: '2026-08-31' })
  })

  // An archived collection is still a place ideas are filed, so it stays
  // selectable — labelled, not hidden (AC-AAT-organize-02).
  it('keeps an archived collection selectable and says it is archived', () => {
    filters()
    expect(
      screen.getByRole('option', { name: 'Antigo (arquivada)' }),
    ).toBeInTheDocument()
  })
})

function collections(overrides: Partial<CollectionsWorkspaceProps> = {}) {
  const props: CollectionsWorkspaceProps = {
    collections: COLLECTIONS,
    loading: false,
    error: null,
    onReload: vi.fn(),
    onCreate: vi.fn(async () => {}),
    onRename: vi.fn(async () => {}),
    onSetStatus: vi.fn(async () => {}),
    onOpenCollection: vi.fn(),
    ...overrides,
  }
  return { props, ...render(<CollectionsWorkspace {...props} />) }
}

describe('CollectionsWorkspace (AC-AAT-organize-02)', () => {
  it('creates a collection and clears the field on success', async () => {
    const onCreate = vi.fn(async () => {})
    const user = userEvent.setup()
    collections({ onCreate })

    await user.type(screen.getByTestId('collection-name'), 'Financeiro')
    await user.click(screen.getByTestId('collection-create'))

    expect(onCreate).toHaveBeenCalledWith('Financeiro')
    await waitFor(() => expect(screen.getByTestId('collection-name')).toHaveValue(''))
  })

  it('refuses to submit an empty name from the window as well', async () => {
    const onCreate = vi.fn(async () => {})
    collections({ onCreate })

    expect(screen.getByTestId('collection-create')).toBeDisabled()
    await userEvent.setup().type(screen.getByTestId('collection-name'), '   ')
    expect(screen.getByTestId('collection-create')).toBeDisabled()
    expect(onCreate).not.toHaveBeenCalled()
  })

  it('renames in place and keeps the previous name until the write succeeds', async () => {
    const onRename = vi.fn(async () => {})
    const user = userEvent.setup()
    collections({ onRename })

    await user.click(screen.getAllByTestId('collection-rename')[0]!)
    const field = screen.getByTestId('collection-rename-input')
    expect(field).toHaveValue('Produto')

    await user.clear(field)
    await user.type(field, 'Descoberta')
    await user.click(screen.getByTestId('collection-rename-save'))

    expect(onRename).toHaveBeenCalledWith('col-1', 'Descoberta')
  })

  it('archives an active collection and restores an archived one', async () => {
    const onSetStatus = vi.fn(async () => {})
    const user = userEvent.setup()
    collections({ onSetStatus })

    await user.click(screen.getByTestId('collection-archive'))
    expect(onSetStatus).toHaveBeenCalledWith('col-1', 'archived')

    await user.click(screen.getByTestId('collection-restore'))
    expect(onSetStatus).toHaveBeenCalledWith('col-2', 'active')
  })

  it('says what archiving a collection does not do', () => {
    collections()
    expect(screen.getByText(/não\s+arquiva nem apaga as ideias/)).toBeInTheDocument()
  })

  it('offers a retry over collections that could not be read', async () => {
    const onReload = vi.fn()
    collections({ error: 'O banco local não respondeu.', collections: [], onReload })

    expect(screen.getByTestId('collections-error')).toHaveTextContent('O banco local não respondeu.')
    await userEvent.setup().click(screen.getByTestId('collections-retry'))
    expect(onReload).toHaveBeenCalledOnce()
  })

  it('explains that collections are optional when there are none', () => {
    collections({ collections: [] })
    expect(screen.getByText('Nenhuma coleção ainda')).toBeInTheDocument()
  })
})

const IDEA: IdeaDetail = {
  id: 'idea-1',
  title: 'Ideia falada',
  finalText: 'texto final',
  sourceText: null,
  origin: 'manual',
  status: 'active',
  createdAt: '2026-08-13T12:00:00Z',
  updatedAt: '2026-08-13T12:00:00Z',
  tags: ['fiscal'],
  collection: null,
  audioKept: false,
  durationMs: null,
  generatedBy: null,
  generatedAt: null,
}

function organisation(overrides: Partial<IdeaOrganisationProps> = {}) {
  const props: IdeaOrganisationProps = {
    idea: IDEA,
    collections: COLLECTIONS,
    onSetCollection: vi.fn(async () => {}),
    onSetTags: vi.fn(async () => {}),
    onCreateCollection: vi.fn(async () => COLLECTIONS[0]!),
    onSuggest: null,
    suggestUnavailableReason: 'Configure um destino de linguagem para pedir sugestões.',
    onApplyTitle: vi.fn(async () => {}),
    ...overrides,
  }
  return { props, ...render(<IdeaOrganisation {...props} />) }
}

describe('IdeaOrganisation tags (AC-AAT-organize-03)', () => {
  it('adds a tag by sending the whole set', async () => {
    const onSetTags = vi.fn(async () => {})
    const user = userEvent.setup()
    organisation({ onSetTags })

    await user.type(screen.getByTestId('idea-tag-input'), 'produto')
    await user.click(screen.getByTestId('idea-tag-add'))

    expect(onSetTags).toHaveBeenCalledWith(['fiscal', 'produto'])
  })

  it('removes a tag by sending the set without it', async () => {
    const onSetTags = vi.fn(async () => {})
    organisation({ onSetTags })

    await userEvent.setup().click(screen.getByTestId('idea-tag-remove-fiscal'))
    expect(onSetTags).toHaveBeenCalledWith([])
  })

  it('does not send a duplicate that differs only in case', async () => {
    const onSetTags = vi.fn(async () => {})
    const user = userEvent.setup()
    organisation({ onSetTags })

    await user.type(screen.getByTestId('idea-tag-input'), 'FISCAL')
    await user.click(screen.getByTestId('idea-tag-add'))

    expect(onSetTags).not.toHaveBeenCalled()
    await waitFor(() => expect(screen.getByTestId('idea-tag-input')).toHaveValue(''))
  })

  it('stops offering the field at the declared limit instead of failing at the boundary', () => {
    organisation({
      idea: { ...IDEA, tags: Array.from({ length: 12 }, (_, index) => `tag${index}`) },
    })
    expect(screen.getByTestId('idea-tag-input')).toBeDisabled()
    expect(screen.getByTestId('idea-tag-input')).toHaveAttribute(
      'placeholder',
      'Limite de 12 tags atingido',
    )
  })
})

describe('IdeaOrganisation collection (AC-AAT-library-02)', () => {
  it('files and unfiles through the same control', async () => {
    const onSetCollection = vi.fn(async () => {})
    const user = userEvent.setup()
    const { unmount } = organisation({ onSetCollection })

    await user.selectOptions(screen.getByTestId('idea-collection'), 'col-1')
    expect(onSetCollection).toHaveBeenCalledWith('col-1')
    unmount()

    organisation({
      idea: { ...IDEA, collection: { id: 'col-1', name: 'Produto', archived: false } },
      onSetCollection,
    })
    await user.selectOptions(screen.getByTestId('idea-collection'), '')
    expect(onSetCollection).toHaveBeenLastCalledWith(null)
  })

  /// An archived collection is not offered to ideas that are not already in it,
  /// but the one that is stays selected — opening the detail must not move it.
  it('keeps an archived collection selected and explains the state', () => {
    organisation({
      idea: { ...IDEA, collection: { id: 'col-2', name: 'Antigo', archived: true } },
    })

    expect(screen.getByTestId('idea-collection')).toHaveValue('col-2')
    expect(screen.getByTestId('idea-collection-archived')).toHaveTextContent(
      /continua na biblioteca/,
    )
  })

  it('does not offer an archived collection to an idea that is not in it', () => {
    organisation()
    expect(screen.queryByRole('option', { name: /Antigo/ })).not.toBeInTheDocument()
    expect(screen.getByRole('option', { name: 'Produto' })).toBeInTheDocument()
  })
})

describe('IdeaOrganisation suggestions (AC-AAT-organize-04)', () => {
  const PROPOSAL = {
    title: 'Nota fiscal do trimestre',
    collection: 'Produto',
    tags: ['contabilidade'],
    collectionExists: true,
  }

  it('labels the proposal and changes nothing on its own', async () => {
    const onSetTags = vi.fn(async () => {})
    const onSetCollection = vi.fn(async () => {})
    const onApplyTitle = vi.fn(async () => {})
    const user = userEvent.setup()
    organisation({
      onSuggest: async () => PROPOSAL,
      onSetTags,
      onSetCollection,
      onApplyTitle,
    })

    await user.click(screen.getByTestId('idea-suggest'))
    await waitFor(() => expect(screen.getByTestId('suggestion-panel')).toBeInTheDocument())

    expect(screen.getByTestId('suggestion-panel')).toHaveTextContent('nada foi alterado ainda')
    expect(onSetTags).not.toHaveBeenCalled()
    expect(onSetCollection).not.toHaveBeenCalled()
    expect(onApplyTitle).not.toHaveBeenCalled()
  })

  it('applies one field at a time', async () => {
    const onSetTags = vi.fn(async () => {})
    const onApplyTitle = vi.fn(async () => {})
    const user = userEvent.setup()
    organisation({ onSuggest: async () => PROPOSAL, onSetTags, onApplyTitle })

    await user.click(screen.getByTestId('idea-suggest'))
    await waitFor(() => expect(screen.getByTestId('suggestion-panel')).toBeInTheDocument())

    await user.click(screen.getByTestId('suggestion-apply-title'))
    expect(onApplyTitle).toHaveBeenCalledWith('Nota fiscal do trimestre')
    expect(onSetTags).not.toHaveBeenCalled()

    // Suggested tags are added to what is already there, never a replacement of
    // a set the user curated by hand.
    await user.click(screen.getByTestId('suggestion-apply-tags'))
    expect(onSetTags).toHaveBeenCalledWith(['fiscal', 'contabilidade'])
  })

  it('says when the model proposed nothing rather than showing empty rows', async () => {
    const user = userEvent.setup()
    organisation({
      onSuggest: async () => ({ title: null, collection: null, tags: [], collectionExists: false }),
    })

    await user.click(screen.getByTestId('idea-suggest'))
    await waitFor(() => expect(screen.getByTestId('suggestion-empty')).toBeInTheDocument())
  })

  it('explains why the suggestion is unavailable instead of failing on click', () => {
    organisation()
    expect(screen.getByTestId('idea-suggest')).toBeDisabled()
    expect(screen.getByTestId('idea-suggest-unavailable')).toHaveTextContent(
      'Configure um destino de linguagem',
    )
  })
})
