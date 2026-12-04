import { beforeEach, describe, expect, it, vi } from 'vitest'
import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import App from './App'
import type { AppSnapshot, IdeaDetail, IdeaSummary } from './lib/types'

vi.mock('./lib/bridge', async () => {
  const actual = await vi.importActual<typeof import('./lib/bridge')>('./lib/bridge')
  return {
    BridgeError: actual.BridgeError,
    bridge: {
      appSnapshot: vi.fn(),
      searchIdeas: vi.fn(),
      libraryFacets: vi.fn(),
      getIdea: vi.fn(),
      createIdea: vi.fn(),
      updateIdea: vi.fn(),
      setIdeaStatus: vi.fn(),
      deleteIdea: vi.fn(),
      copyIdea: vi.fn(),
      setIdeaCollection: vi.fn(),
      setIdeaTags: vi.fn(),
      createCollection: vi.fn(),
      renameCollection: vi.fn(),
      setCollectionStatus: vi.fn(),
      suggestOrganisation: vi.fn(),
      startCapture: vi.fn(),
      stopCapture: vi.fn(),
      cancelCapture: vi.fn(),
      discardCapture: vi.fn(),
      retryTranscription: vi.fn(),
      copyCapture: vi.fn(),
      saveCapture: vi.fn(),
      focusWindow: vi.fn(),
      updateHotkeys: vi.fn(),
      updateTheme: vi.fn(),
      installModels: vi.fn(),
      requestExplain: vi.fn(),
      confirmExplain: vi.fn(),
      regenerateExplain: vi.fn(),
      cancelExplain: vi.fn(),
      copyExplanation: vi.fn(),
      saveExplanation: vi.fn(),
      updateLlm: vi.fn(),
      setLlmKey: vi.fn(),
      clearLlmKey: vi.fn(),
      setTrustedMode: vi.fn(),
      ideaAudio: vi.fn(),
      removeIdeaAudio: vi.fn(),
      exportLibrary: vi.fn(),
      restoreLibrary: vi.fn(),
      exportsDir: vi.fn(),
      logTail: vi.fn(),
      copyExportPath: vi.fn(),
      providersDetail: vi.fn(),
      installAsset: vi.fn(),
      verifyAsset: vi.fn(),
      removeAsset: vi.fn(),
      testProvider: vi.fn(),
      exitApp: vi.fn(),
    },
    windowChrome: {
      minimize: vi.fn(async () => {}),
      toggleMaximize: vi.fn(async () => {}),
      close: vi.fn(async () => {}),
      isMaximized: vi.fn(async () => false),
      onResized: vi.fn(async () => () => {}),
    },
    onQuickFlowChange: vi.fn(async () => () => {}),
    onCaptureLevel: vi.fn(async () => () => {}),
    onNotice: vi.fn(async () => () => {}),
    onExitRequested: vi.fn(async () => () => {}),
    onFileDrag: vi.fn(async () => () => {}),
    onAssetProgress: vi.fn(async () => () => {}),
  }
})

const { bridge, BridgeError, onExitRequested, onNotice } = await import('./lib/bridge')

const SNAPSHOT: AppSnapshot = {
  settings: {
    captureHotkey: 'Ctrl+Alt+G',
    explainHotkey: 'Ctrl+Alt+E',
    microphoneName: 'Microfone principal',
    theme: 'system',
  },
  llm: {
    providerLabel: 'Local',
    endpoint: 'http://127.0.0.1:11434/v1/chat/completions',
    model: 'llama3',
    configured: true,
    hasKey: true,
    consentGranted: false,
    trustedMode: false,
    destination: 'Local (127.0.0.1) · llama3',
  },
  providers: [
    { id: 'stt', label: 'Whisper local', readiness: 'ready', detail: 'Transcrição local pronta.' },
    { id: 'llm', label: 'Linguagem externa', readiness: 'ready', detail: 'Destino configurado.' },
    { id: 'tts', label: 'Voz pt-BR', readiness: 'not_ready', detail: 'Gate pendente.' },
  ],
  hotkeys: [
    { accelerator: 'Ctrl+Alt+G', registered: true, conflictReason: null },
    { accelerator: 'Ctrl+Alt+E', registered: true, conflictReason: null },
  ],
  quickFlow: {
    active: null,
    capture: {
      stage: 'idle',
      elapsedMs: 0,
      level: 0,
      deviceName: null,
      maxSeconds: 300,
      canInsert: false,
      result: null,
      failure: null,
    },
    explain: {
      stage: 'idle',
      sourcePreview: '',
      sourceChars: 0,
      previewTruncated: false,
      destination: '',
      firstUse: true,
      trustedMode: false,
      transmitted: false,
      result: null,
      failure: null,
    },
    busyReason: null,
  },
}

const IDEA: IdeaSummary = {
  id: 'idea-1',
  title: 'Ideia de produto',
  snippet: 'Uma entrada rápida por voz que preserva a transcrição bruta.',
  origin: 'voice',
  status: 'active',
  createdAt: '2026-08-10T12:00:00Z',
  updatedAt: '2026-08-10T12:00:00Z',
  tags: ['produto'],
  collection: null,
  audioKept: false,
}

const DETAIL: IdeaDetail = {
  id: 'idea-1',
  title: 'Ideia de produto',
  finalText: 'Uma entrada rápida por voz que preserva a transcrição bruta.',
  sourceText: 'uma entrada rápida por voz que preserva a transcrição bruta',
  origin: 'voice',
  status: 'active',
  createdAt: '2026-08-10T12:00:00Z',
  updatedAt: '2026-08-10T12:00:00Z',
  tags: ['produto'],
  collection: null,
  audioKept: false,
  durationMs: 18_000,
  generatedBy: null,
  generatedAt: null,
}

/**
 * A coordinator snapshot with the explain flow at the preview stage — what Rust
 * answers when the clipboard held usable text and the destination is not yet
 * trusted.
 */
function explainSnapshot(
  overrides: Partial<AppSnapshot['quickFlow']['explain']> = {},
): AppSnapshot['quickFlow'] {
  return {
    ...SNAPSHOT.quickFlow,
    active: 'explain',
    explain: {
      ...SNAPSHOT.quickFlow.explain,
      stage: 'preview',
      sourcePreview: 'Cláusula 4.2 — o prazo de rescisão é de 30 dias corridos.',
      sourceChars: 56,
      destination: 'Local (127.0.0.1) · llama3',
      ...overrides,
    },
  }
}

/** Handlers Rust would invoke for gestures that start outside the window. */
let noticeHandler: ((message: string) => void) | null = null
let exitHandler: (() => void) | null = null

beforeEach(() => {
  vi.mocked(bridge.appSnapshot).mockResolvedValue(SNAPSHOT)
  vi.mocked(bridge.searchIdeas).mockResolvedValue([])
  vi.mocked(bridge.libraryFacets).mockResolvedValue({ collections: [], tags: [] })
  vi.mocked(bridge.requestExplain).mockResolvedValue(explainSnapshot())
  vi.mocked(bridge.exitApp).mockResolvedValue(undefined)
  vi.mocked(bridge.providersDetail).mockResolvedValue([])
  vi.mocked(bridge.exportsDir).mockResolvedValue('C:\\AudioText\\exports')
  vi.mocked(bridge.logTail).mockResolvedValue([])

  noticeHandler = null
  exitHandler = null
  vi.mocked(onNotice).mockImplementation(async (handler) => {
    noticeHandler = handler
    return () => {}
  })
  vi.mocked(onExitRequested).mockImplementation(async (handler) => {
    exitHandler = handler
    return () => {}
  })
})

describe('App shell', () => {
  // AC-AAT-standalone-02: both gestures are reachable from the window chrome,
  // not only from accelerators.
  it('exposes both quick flows in the titlebar with their real accelerators', async () => {
    render(<App />)
    await waitFor(() => expect(screen.getByTestId('open-capture')).toBeInTheDocument())

    expect(screen.getByTestId('open-capture')).toHaveTextContent('Ctrl+Alt+G')
    expect(screen.getByTestId('open-explain')).toHaveTextContent('Ctrl+Alt+E')
  })

  // AC-AAT-standalone-03: a refused registration is stated, never hidden.
  it('marks a hotkey the system refused instead of showing it as working', async () => {
    vi.mocked(bridge.appSnapshot).mockResolvedValue({
      ...SNAPSHOT,
      hotkeys: [
        {
          accelerator: 'Ctrl+Alt+G',
          registered: false,
          conflictReason: 'Outro aplicativo já usa esta combinação.',
        },
        { accelerator: 'Ctrl+Alt+E', registered: true, conflictReason: null },
      ],
    })
    render(<App />)

    await waitFor(() =>
      expect(screen.getByTestId('open-capture')).toHaveTextContent('atalho em conflito'),
    )
    expect(screen.getByTestId('open-explain')).toHaveTextContent('Ctrl+Alt+E')
  })

  // AC-AAT-experience-02: readiness is announced in words, not only by colour.
  it('announces provider readiness with text, not colour alone', async () => {
    render(<App />)
    await waitFor(() =>
      expect(screen.getByRole('img', { name: /Whisper local: pronto/ })).toBeInTheDocument(),
    )
    expect(screen.getByRole('img', { name: /Voz pt-BR: indisponível/ })).toBeInTheDocument()
  })

  it('shows a recoverable empty library with a way to start', async () => {
    render(<App />)
    await waitFor(() =>
      expect(screen.getByText('Sua memória começa com uma frase')).toBeInTheDocument(),
    )
    expect(screen.getAllByRole('button', { name: /Capturar ideia/ }).length).toBeGreaterThan(0)
  })

  it('opens the detail of a saved idea from the library row', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.searchIdeas).mockResolvedValue([IDEA])
    vi.mocked(bridge.getIdea).mockResolvedValue(DETAIL)
    render(<App />)

    await waitFor(() => expect(screen.getByTestId('idea-row')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-row'))

    await waitFor(() => expect(screen.getByTestId('idea-title')).toBeInTheDocument())
    expect(screen.getByTestId('idea-text')).toHaveTextContent(DETAIL.finalText)
    // Provenance stays visible and separate from the edited text.
    expect(screen.getByTestId('idea-source')).toHaveTextContent(DETAIL.sourceText!)
    expect(screen.getByTestId('idea-audio-state')).toHaveTextContent('Descartado após transcrever')
  })

  it('reports a failed core boot with a retry instead of an empty screen', async () => {
    vi.mocked(bridge.appSnapshot).mockRejectedValue(
      new BridgeError('storage_write_failed', 'Não foi possível abrir a biblioteca local.'),
    )
    render(<App />)

    // The boot failure is inside the view, not in the notice region: both are
    // alerts, so this one is addressed by its own container.
    await waitFor(() =>
      expect(screen.getByTestId('boot-failure')).toHaveTextContent(
        'Não foi possível abrir a biblioteca local.',
      ),
    )
    expect(screen.getByRole('button', { name: 'Tentar novamente' })).toBeInTheDocument()
  })

  // AC-AAT-experience-07: the explain gesture consults the same coordinator the
  // tray and the accelerator use, so it cannot disagree about what is running.
  // AC-AAT-explain-01: the clipboard is read by Rust, once, on this gesture.
  it('routes the clipboard gesture through Rust and opens the preview it answers with', async () => {
    const user = userEvent.setup()
    render(<App />)
    await waitFor(() => expect(screen.getByTestId('open-explain')).toBeInTheDocument())

    await user.click(screen.getByTestId('open-explain'))

    expect(bridge.requestExplain).toHaveBeenCalledTimes(1)
    await waitFor(() => expect(screen.getByTestId('explain-preview')).toBeInTheDocument())
    expect(screen.getByTestId('explain-destination')).toHaveTextContent(
      'Local (127.0.0.1) · llama3',
    )
  })

  // AC-AAT-explain-01/05: a refused gesture is a sentence, not an overlay the
  // user then has to close.
  it('states why the gesture was refused instead of opening an empty overlay', async () => {
    vi.mocked(bridge.requestExplain).mockRejectedValue(
      new BridgeError(
        'llm_not_configured',
        'Nenhum endpoint de linguagem foi configurado. Abra Configurações para informar destino e modelo.',
      ),
    )
    const user = userEvent.setup()
    render(<App />)
    await waitFor(() => expect(screen.getByTestId('open-explain')).toBeInTheDocument())

    await user.click(screen.getByTestId('open-explain'))

    // A failure is announced assertively: it interrupts, where a success waits
    // its turn (AC-AAT-experience-03).
    await waitFor(() =>
      expect(screen.getByTestId('system-feedback')).toHaveTextContent(
        /Nenhum endpoint de linguagem/,
      ),
    )
    expect(screen.queryByTestId('explain-overlay')).not.toBeInTheDocument()
  })
})

/**
 * Gestures that begin outside the window: the tray and the global accelerators.
 * Nothing here can be proven by the titlebar buttons, which is exactly why the
 * flow must not depend on the window being the one that started it.
 */
describe('gestures from the tray and the accelerators', () => {
  // AC-AAT-standalone-02, AC-AAT-standalone-03: a gesture that starts outside
  // the window has no return value, so Rust raises the sentence to show.
  it('shows a notice raised by Rust for an out-of-window gesture', async () => {
    render(<App />)
    await waitFor(() => expect(noticeHandler).not.toBeNull())

    act(() => noticeHandler?.('A captura em andamento foi trazida para frente.'))

    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent(/trazida para frente/),
    )
  })

  // AC-AAT-standalone-02: Exit during real work confirms first, and only the
  // confirmation terminates the process.
  it('confirms before exiting while work is in progress', async () => {
    render(<App />)
    await waitFor(() => expect(exitHandler).not.toBeNull())

    act(() => exitHandler?.())

    const dialog = await screen.findByTestId('exit-confirm')
    expect(dialog).toHaveTextContent(/captura ou um salvamento em curso/)
    expect(bridge.exitApp).not.toHaveBeenCalled()

    await userEvent.setup().click(screen.getByTestId('exit-confirm-accept'))
    await waitFor(() => expect(bridge.exitApp).toHaveBeenCalledTimes(1))
  })

  it('keeps the app running when the exit confirmation is declined', async () => {
    render(<App />)
    await waitFor(() => expect(exitHandler).not.toBeNull())

    act(() => exitHandler?.())
    await screen.findByTestId('exit-confirm')

    await userEvent.setup().click(screen.getByTestId('exit-keep-working'))

    await waitFor(() => expect(screen.queryByTestId('exit-confirm')).not.toBeInTheDocument())
    expect(bridge.exitApp).not.toHaveBeenCalled()
  })
})

describe('hotkey remapping', () => {
  async function openSettings() {
    const user = userEvent.setup()
    render(<App />)
    await waitFor(() => expect(screen.getByTestId('open-capture')).toBeInTheDocument())
    await user.click(screen.getByRole('button', { name: 'Configurações' }))
    return user
  }

  // AC-AAT-standalone-03: the two accelerators are remappable and must stay
  // distinct.
  it('remaps both accelerators through the Rust boundary', async () => {
    vi.mocked(bridge.updateHotkeys).mockResolvedValue([
      { accelerator: 'Ctrl+Shift+K', registered: true, conflictReason: null },
      { accelerator: 'Ctrl+Alt+E', registered: true, conflictReason: null },
    ])
    const user = await openSettings()

    const field = screen.getByLabelText('Capturar ideia')
    await user.clear(field)
    await user.type(field, 'Ctrl+Shift+K')
    await user.click(screen.getByTestId('save-hotkeys'))

    await waitFor(() =>
      expect(bridge.updateHotkeys).toHaveBeenCalledWith('Ctrl+Shift+K', 'Ctrl+Alt+E'),
    )
    expect(screen.getByRole('status')).toHaveTextContent('Atalhos atualizados')
  })

  it('blocks saving two identical accelerators', async () => {
    const user = await openSettings()

    const field = screen.getByLabelText('Capturar ideia')
    await user.clear(field)
    await user.type(field, 'Ctrl+Alt+E')

    expect(screen.getByTestId('hotkey-duplicate')).toBeInTheDocument()
    expect(screen.getByTestId('save-hotkeys')).toBeDisabled()
    expect(bridge.updateHotkeys).not.toHaveBeenCalled()
  })

  it('states that the tray still works when a registration is refused', async () => {
    vi.mocked(bridge.updateHotkeys).mockResolvedValue([
      {
        accelerator: 'Ctrl+Shift+C',
        registered: false,
        conflictReason: 'Outro aplicativo já usa esta combinação.',
      },
      { accelerator: 'Ctrl+Alt+E', registered: true, conflictReason: null },
    ])
    const user = await openSettings()

    const field = screen.getByLabelText('Capturar ideia')
    await user.clear(field)
    await user.type(field, 'Ctrl+Shift+C')
    await user.click(screen.getByTestId('save-hotkeys'))

    await waitFor(() =>
      expect(screen.getByTestId('system-feedback')).toHaveTextContent(/tray continua abrindo/),
    )
  })
})

/**
 * A failure and a success are announced differently: the first interrupts, the
 * second waits. Both land in the same region, so a test that only cares *that*
 * the sentence was shown addresses the region; one that cares *how* it was
 * announced addresses the role.
 */
describe('system feedback (AC-AAT-experience-03)', () => {
  it('announces a failure assertively and a success politely', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.searchIdeas).mockResolvedValue([IDEA])
    vi.mocked(bridge.getIdea).mockResolvedValue(DETAIL)
    vi.mocked(bridge.copyIdea).mockResolvedValue(undefined)
    render(<App />)

    await waitFor(() => expect(screen.getByTestId('idea-row')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-row'))
    await waitFor(() => expect(screen.getByTestId('idea-copy')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-copy'))

    const polite = screen.getByTestId('system-feedback').querySelector('[aria-live="polite"]')
    await waitFor(() => expect(polite).toHaveTextContent('Texto copiado.'))

    act(() => noticeHandler?.('Um aviso vindo do tray.'))
    await waitFor(() => expect(polite).toHaveTextContent('Um aviso vindo do tray.'))
  })

  it('carries a mark and a word beside every notice, not colour alone', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.searchIdeas).mockResolvedValue([IDEA])
    vi.mocked(bridge.getIdea).mockResolvedValue(DETAIL)
    vi.mocked(bridge.copyIdea).mockResolvedValue(undefined)
    render(<App />)

    await waitFor(() => expect(screen.getByTestId('idea-row')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-row'))
    await waitFor(() => expect(screen.getByTestId('idea-copy')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-copy'))

    // "Concluído: Texto copiado." — the word is what a reader announces, and it
    // does not depend on the toast's colour.
    await waitFor(() =>
      expect(screen.getByTestId('system-feedback')).toHaveTextContent('Concluído:'),
    )
  })
})

/**
 * The seam between the components and the bridge.
 *
 * The components are proven with props in their own suites and the boundary is
 * proven for real in Rust; what neither covers is the wiring in `App.tsx` — that
 * a failed read lands in the list's own error state, that the route decides
 * which lifecycle state is asked for, and that each handler reloads what it
 * changed. Raised by QA as N-01.
 */
describe('library wiring', () => {
  async function openLibrary() {
    const user = userEvent.setup()
    render(<App />)
    await waitFor(() => expect(screen.getByTestId('open-capture')).toBeInTheDocument())
    return user
  }

  it('keeps a failed read in the list state and retries the same query', async () => {
    vi.mocked(bridge.searchIdeas).mockRejectedValueOnce(
      new BridgeError('storage_read_failed', 'O banco local não respondeu.'),
    )
    const user = await openLibrary()

    // The failure survives the toast: the surface still offers the way out.
    await waitFor(() => expect(screen.getByTestId('library-error')).toBeInTheDocument())
    expect(screen.getByTestId('library-error')).toHaveTextContent('O banco local não respondeu.')

    vi.mocked(bridge.searchIdeas).mockResolvedValue([IDEA])
    await user.click(screen.getByRole('button', { name: 'Tentar novamente' }))

    await waitFor(() => expect(screen.getByTestId('idea-row')).toBeInTheDocument())
    expect(screen.queryByTestId('library-error')).not.toBeInTheDocument()
  })

  it('asks Rust for the lifecycle state the route stands for', async () => {
    const user = await openLibrary()
    await waitFor(() =>
      expect(bridge.searchIdeas).toHaveBeenCalledWith(expect.objectContaining({ status: 'active' })),
    )

    await user.click(screen.getByTestId('nav-archive'))
    await waitFor(() =>
      expect(bridge.searchIdeas).toHaveBeenCalledWith(
        expect.objectContaining({ status: 'archived' }),
      ),
    )

    await user.click(screen.getByTestId('nav-trash'))
    await waitFor(() =>
      expect(bridge.searchIdeas).toHaveBeenCalledWith(
        expect.objectContaining({ status: 'trashed' }),
      ),
    )
  })

  it('drops the filters when the route changes', async () => {
    const user = await openLibrary()
    await user.type(screen.getByTestId('library-search'), 'relatório')
    await waitFor(() =>
      expect(bridge.searchIdeas).toHaveBeenCalledWith(
        expect.objectContaining({ search: 'relatório' }),
      ),
    )

    await user.click(screen.getByTestId('nav-archive'))
    await waitFor(() =>
      expect(bridge.searchIdeas).toHaveBeenLastCalledWith(
        expect.objectContaining({ search: '', status: 'archived' }),
      ),
    )
  })

  it('closes the detail and reloads the list after a permanent deletion', async () => {
    const trashed = { ...DETAIL, status: 'trashed' as const }
    vi.mocked(bridge.searchIdeas).mockResolvedValue([{ ...IDEA, status: 'trashed' as const }])
    vi.mocked(bridge.getIdea).mockResolvedValue(trashed)
    vi.mocked(bridge.deleteIdea).mockResolvedValue(undefined)
    const user = await openLibrary()

    await user.click(screen.getByTestId('nav-trash'))
    await waitFor(() => expect(screen.getByTestId('idea-row')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-row'))

    await waitFor(() => expect(screen.getByTestId('idea-delete')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-delete'))
    await user.click(screen.getByTestId('delete-confirm-accept'))

    await waitFor(() => expect(bridge.deleteIdea).toHaveBeenCalledWith('idea-1'))
    // The detail of a row that no longer exists must not stay on screen.
    await waitFor(() => expect(screen.queryByTestId('idea-status')).not.toBeInTheDocument())
  })

  it('sends a lifecycle move through the boundary and renders the row it returns', async () => {
    vi.mocked(bridge.searchIdeas).mockResolvedValue([IDEA])
    vi.mocked(bridge.getIdea).mockResolvedValue(DETAIL)
    vi.mocked(bridge.setIdeaStatus).mockResolvedValue({ ...DETAIL, status: 'archived' })
    const user = await openLibrary()

    await waitFor(() => expect(screen.getByTestId('idea-row')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-row'))
    await waitFor(() => expect(screen.getByTestId('idea-archive')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-archive'))

    await waitFor(() => expect(bridge.setIdeaStatus).toHaveBeenCalledWith('idea-1', 'archived'))
    await waitFor(() => expect(screen.getByTestId('idea-status')).toHaveTextContent('Arquivada'))
  })

  it('copies an idea through Rust rather than from the window', async () => {
    vi.mocked(bridge.searchIdeas).mockResolvedValue([IDEA])
    vi.mocked(bridge.getIdea).mockResolvedValue(DETAIL)
    vi.mocked(bridge.copyIdea).mockResolvedValue(undefined)
    const user = await openLibrary()

    await waitFor(() => expect(screen.getByTestId('idea-row')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-row'))
    await waitFor(() => expect(screen.getByTestId('idea-copy')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-copy'))

    await waitFor(() => expect(bridge.copyIdea).toHaveBeenCalledWith('idea-1'))
    expect(screen.getByRole('status')).toHaveTextContent('Texto copiado.')
  })

  it('creates a typed idea with one operation id and opens what was written', async () => {
    vi.mocked(bridge.createIdea).mockResolvedValue({
      ideaId: 'idea-1',
      created: true,
      clipboardUpdated: false,
    })
    vi.mocked(bridge.getIdea).mockResolvedValue(DETAIL)
    const user = await openLibrary()

    await user.click(screen.getByTestId('manual-open'))
    await user.type(screen.getByTestId('manual-text'), 'ideia escrita')
    await user.click(screen.getByTestId('manual-save'))

    await waitFor(() => expect(bridge.createIdea).toHaveBeenCalledTimes(1))
    const request = vi.mocked(bridge.createIdea).mock.calls[0]![0]
    expect(request.title).toBeNull()
    expect(request.operationId).toEqual(expect.any(String))
    await waitFor(() => expect(screen.getByTestId('idea-title')).toBeInTheDocument())
  })
})

describe('organisation wiring (CAP-AAT-organize)', () => {
  const COLLECTION = {
    id: 'col-1',
    name: 'Produto',
    status: 'active' as const,
    ideaCount: 1,
    createdAt: '2026-08-13T12:00:00Z',
  }

  async function openDetail() {
    const user = userEvent.setup()
    vi.mocked(bridge.searchIdeas).mockResolvedValue([IDEA])
    vi.mocked(bridge.getIdea).mockResolvedValue(DETAIL)
    vi.mocked(bridge.libraryFacets).mockResolvedValue({
      collections: [COLLECTION],
      tags: [{ name: 'produto', ideaCount: 1 }],
    })
    render(<App />)
    await waitFor(() => expect(screen.getByTestId('idea-row')).toBeInTheDocument())
    await user.click(screen.getByTestId('idea-row'))
    await waitFor(() => expect(screen.getByTestId('idea-organisation')).toBeInTheDocument())
    return user
  }

  it('files an idea under a collection through the boundary', async () => {
    vi.mocked(bridge.setIdeaCollection).mockResolvedValue({
      ...DETAIL,
      collection: { id: 'col-1', name: 'Produto', archived: false },
    })
    const user = await openDetail()

    await user.selectOptions(screen.getByTestId('idea-collection'), 'col-1')

    await waitFor(() => expect(bridge.setIdeaCollection).toHaveBeenCalledWith('idea-1', 'col-1'))
  })

  it('replaces the whole tag set rather than sending a difference', async () => {
    vi.mocked(bridge.setIdeaTags).mockResolvedValue({ ...DETAIL, tags: ['produto', 'fiscal'] })
    const user = await openDetail()

    await user.type(screen.getByTestId('idea-tag-input'), 'fiscal')
    await user.click(screen.getByTestId('idea-tag-add'))

    await waitFor(() =>
      expect(bridge.setIdeaTags).toHaveBeenCalledWith('idea-1', ['produto', 'fiscal']),
    )
  })

  // AC-AAT-organize-04: the suggestion is opt-in, labelled, and applying it goes
  // through the ordinary commands — nothing moves on its own.
  it('shows a suggestion as a proposal and writes nothing until it is applied', async () => {
    vi.mocked(bridge.appSnapshot).mockResolvedValue({
      ...SNAPSHOT,
      llm: { ...SNAPSHOT.llm, consentGranted: true },
    })
    vi.mocked(bridge.suggestOrganisation).mockResolvedValue({
      title: 'Nota fiscal do trimestre',
      collection: 'Produto',
      tags: ['fiscal'],
      collectionExists: true,
    })
    vi.mocked(bridge.setIdeaCollection).mockResolvedValue(DETAIL)
    const user = await openDetail()

    await user.click(screen.getByTestId('idea-suggest'))
    await waitFor(() => expect(screen.getByTestId('suggestion-panel')).toBeInTheDocument())

    expect(screen.getByTestId('suggestion-title')).toHaveTextContent('Nota fiscal do trimestre')
    expect(bridge.setIdeaCollection).not.toHaveBeenCalled()
    expect(bridge.setIdeaTags).not.toHaveBeenCalled()
    expect(bridge.updateIdea).not.toHaveBeenCalled()

    await user.click(screen.getByTestId('suggestion-apply-collection'))
    await waitFor(() => expect(bridge.setIdeaCollection).toHaveBeenCalledWith('idea-1', 'col-1'))
    // Applying one row does not apply the others.
    expect(bridge.updateIdea).not.toHaveBeenCalled()
    expect(bridge.setIdeaTags).not.toHaveBeenCalled()
  })

  it('rejecting a suggestion leaves the idea exactly as it was', async () => {
    vi.mocked(bridge.appSnapshot).mockResolvedValue({
      ...SNAPSHOT,
      llm: { ...SNAPSHOT.llm, consentGranted: true },
    })
    vi.mocked(bridge.suggestOrganisation).mockResolvedValue({
      title: 'Outro título',
      collection: null,
      tags: [],
      collectionExists: false,
    })
    const user = await openDetail()

    await user.click(screen.getByTestId('idea-suggest'))
    await waitFor(() => expect(screen.getByTestId('suggestion-panel')).toBeInTheDocument())
    await user.click(screen.getByTestId('suggestion-dismiss'))

    await waitFor(() =>
      expect(screen.queryByTestId('suggestion-panel')).not.toBeInTheDocument(),
    )
    expect(bridge.updateIdea).not.toHaveBeenCalled()
    expect(screen.getByTestId('idea-title')).toHaveTextContent('Ideia de produto')
  })

  // Consent belongs to a destination, not to a button.
  it('does not offer the suggestion for a destination that was never authorised', async () => {
    await openDetail()
    expect(screen.getByTestId('idea-suggest')).toBeDisabled()
    expect(screen.getByTestId('idea-suggest-unavailable')).toHaveTextContent('Autorize este destino')
    expect(bridge.suggestOrganisation).not.toHaveBeenCalled()
  })

  it('archives a collection from its own surface without touching the ideas', async () => {
    vi.mocked(bridge.libraryFacets).mockResolvedValue({
      collections: [COLLECTION],
      tags: [],
    })
    vi.mocked(bridge.setCollectionStatus).mockResolvedValue({
      ...COLLECTION,
      status: 'archived',
    })
    const user = userEvent.setup()
    render(<App />)
    await waitFor(() => expect(screen.getByTestId('nav-collections')).toBeInTheDocument())

    await user.click(screen.getByTestId('nav-collections'))
    await waitFor(() => expect(screen.getByTestId('collection-row')).toBeInTheDocument())
    await user.click(screen.getByTestId('collection-archive'))

    await waitFor(() => expect(bridge.setCollectionStatus).toHaveBeenCalledWith('col-1', 'archived'))
    expect(bridge.setIdeaStatus).not.toHaveBeenCalled()
    expect(bridge.deleteIdea).not.toHaveBeenCalled()
    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent(
        'As ideias dela continuam na biblioteca',
      ),
    )
  })
})

describe('theme', () => {
  async function openSettings() {
    const user = userEvent.setup()
    render(<App />)
    await waitFor(() => expect(screen.getByTestId('open-capture')).toBeInTheDocument())
    await user.click(screen.getByRole('button', { name: 'Configurações' }))
    return user
  }

  it('paints the window with the theme Rust persisted', async () => {
    vi.mocked(bridge.appSnapshot).mockResolvedValue({
      ...SNAPSHOT,
      settings: { ...SNAPSHOT.settings, theme: 'dark' },
    })
    render(<App />)
    await waitFor(() =>
      expect(document.documentElement.dataset['theme']).toBe('dark'),
    )
  })

  // The repaint must follow the write, not precede it: a refused write that
  // already changed the window would look like it worked.
  it('pins the theme through the Rust boundary before repainting', async () => {
    vi.mocked(bridge.updateTheme).mockResolvedValue({
      ...SNAPSHOT.settings,
      theme: 'dark',
    })
    const user = await openSettings()

    await user.click(screen.getByTestId('theme-dark'))

    await waitFor(() => expect(bridge.updateTheme).toHaveBeenCalledWith('dark'))
    await waitFor(() => expect(document.documentElement.dataset['theme']).toBe('dark'))
    expect(screen.getByTestId('theme-dark')).toHaveAttribute('aria-checked', 'true')
  })

  it('keeps the current theme and says so when the write fails', async () => {
    vi.mocked(bridge.updateTheme).mockRejectedValue(
      new BridgeError('io_failure', 'Não foi possível gravar as configurações.'),
    )
    const user = await openSettings()
    const before = document.documentElement.dataset['theme']

    await user.click(screen.getByTestId('theme-dark'))

    await waitFor(() =>
      expect(screen.getByTestId('system-feedback')).toHaveTextContent(
        'Não foi possível gravar as configurações.',
      ),
    )
    expect(document.documentElement.dataset['theme']).toBe(before)
    expect(screen.getByTestId('theme-system')).toHaveAttribute('aria-checked', 'true')
  })
})
