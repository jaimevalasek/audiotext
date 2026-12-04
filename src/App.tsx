import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AppShell, type ShellRoute } from './components/AppShell'
import { SystemFeedback, type Notice, type NoticeTone } from './components/SystemFeedback'
import { CaptureOverlay } from './features/capture/CaptureOverlay'
import { FileDropHint } from './features/capture/FileDropHint'
import { useCapture } from './features/capture/useCapture'
import { ExplainOverlay } from './features/explain/ExplainOverlay'
import { useExplain } from './features/explain/useExplain'
import { IdeaDetail } from './features/library/IdeaDetail'
import { LibraryWorkspace } from './features/library/LibraryWorkspace'
import { CollectionsWorkspace } from './features/organize/Organization'
import { DataSettings } from './features/settings/DataSettings'
import { SettingsPage } from './features/settings/SettingsPage'
import { BridgeError, bridge, onExitRequested, onNotice } from './lib/bridge'
import { applyTheme, watchSystemTheme } from './lib/theme'
import type { UnlistenFn } from '@tauri-apps/api/event'
import type {
  AppSnapshot,
  CollectionSummary,
  IdeaDetail as IdeaDetailModel,
  IdeaFilter,
  IdeaStatus,
  IdeaSummary,
  LibraryFacets,
} from './lib/types'
import { EMPTY_FILTER, isFiltered } from './lib/types'

type Tone = NoticeTone

const EMPTY_SNAPSHOT: AppSnapshot = {
  settings: {
    captureHotkey: 'Ctrl+Alt+G',
    explainHotkey: 'Ctrl+Alt+E',
    microphoneName: null,
    theme: 'system',
  },
  llm: {
    providerLabel: '',
    endpoint: '',
    model: '',
    configured: false,
    hasKey: false,
    consentGranted: false,
    trustedMode: false,
    destination: 'destino não configurado',
  },
  providers: [],
  hotkeys: [],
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

/**
 * The three list surfaces map to the three lifecycle states; Settings is the
 * only route that is not a list. Keeping the map here means Rust decides what
 * "archived" contains and the shell only decides which one is on screen.
 */
const ROUTE_STATUS: Partial<Record<ShellRoute, IdeaStatus>> = {
  library: 'active',
  archive: 'archived',
  trash: 'trashed',
}

export default function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot>(EMPTY_SNAPSHOT)
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [route, setRoute] = useState<ShellRoute>('library')
  const [ideas, setIdeas] = useState<IdeaSummary[]>([])
  const [openIdea, setOpenIdea] = useState<IdeaDetailModel | null>(null)
  const [notices, setNotices] = useState<Notice[]>([])
  const [exitPending, setExitPending] = useState(false)
  const [filter, setFilter] = useState<IdeaFilter>(EMPTY_FILTER)
  const [listLoading, setListLoading] = useState(false)
  const [listError, setListError] = useState<string | null>(null)
  const [libraryCount, setLibraryCount] = useState(0)
  const [facets, setFacets] = useState<LibraryFacets>({ collections: [], tags: [] })
  const [facetsError, setFacetsError] = useState<string | null>(null)
  const [facetsLoading, setFacetsLoading] = useState(false)

  const notify = useCallback((message: string, tone: Tone) => {
    const id = Date.now() + Math.random()
    setNotices((current) => [...current, { id, message, tone }])
    window.setTimeout(() => {
      setNotices((current) => current.filter((notice) => notice.id !== id))
    }, 4000)
  }, [])

  const listStatus = ROUTE_STATUS[route] ?? null

  /**
   * Ticket of the most recent list read. Typing in the search field changes the
   * filter on every keystroke and each change starts a read, so several are in
   * flight at once and they do not necessarily come back in the order they were
   * sent — a slower query for "ide" can land after the quicker one for "ideia"
   * and leave the list showing a term the user has already finished typing.
   * Only the newest ticket may write, which makes the last read the one on
   * screen regardless of what the others do.
   */
  const listTicket = useRef(0)

  /**
   * Reads one lifecycle state. The failure lands in `listError` rather than only
   * in a toast: a list that could not be read must keep offering a retry after
   * the notice is gone (AC-AAT-library-04).
   */
  const refreshLibrary = useCallback(
    async (status: IdeaStatus | null, current: IdeaFilter) => {
      if (status === null) return
      const ticket = ++listTicket.current
      setListLoading(true)
      try {
        const next = await bridge.searchIdeas({ ...current, status })
        if (ticket !== listTicket.current) return
        setIdeas(next)
        setListError(null)
        // The rail badge counts the library itself, not whatever slice is on
        // screen: it would be misleading for it to show the trash's size while
        // the user is standing in the trash, or a filtered count while they are
        // narrowing one.
        if (status === 'active' && !isFiltered(current)) setLibraryCount(next.length)
      } catch (error) {
        if (ticket !== listTicket.current) return
        const message =
          error instanceof BridgeError ? error.message : 'Não foi possível ler esta lista.'
        setIdeas([])
        setListError(message)
        notify(message, 'error')
      } finally {
        // A superseded read must not clear the spinner the newer one raised.
        if (ticket === listTicket.current) setListLoading(false)
      }
    },
    [notify],
  )

  const reloadCurrentList = useCallback(
    () => refreshLibrary(listStatus, filter),
    [filter, listStatus, refreshLibrary],
  )

  /**
   * Collections and tags for the filter controls and the detail panel.
   *
   * Read separately from the list because they change on their own schedule:
   * renaming a collection must repaint the controls without re-running the
   * query the user is in the middle of typing.
   */
  const refreshFacets = useCallback(async () => {
    setFacetsLoading(true)
    try {
      setFacets(await bridge.libraryFacets())
      setFacetsError(null)
    } catch (error) {
      const message =
        error instanceof BridgeError
          ? error.message
          : 'Não foi possível ler coleções e tags.'
      setFacetsError(message)
    } finally {
      setFacetsLoading(false)
    }
  }, [])

  useEffect(() => {
    let cancelled = false
    const load = async () => {
      try {
        const next = await bridge.appSnapshot()
        if (cancelled) return
        setSnapshot(next)
        setLoadError(null)
      } catch (error) {
        if (cancelled) return
        setLoadError(
          error instanceof BridgeError
            ? error.message
            : 'O núcleo do aplicativo não respondeu.',
        )
      } finally {
        if (!cancelled) setLoading(false)
      }
    }
    void load()
    return () => {
      cancelled = true
    }
  }, [])

  // The list follows the route and the search term. Keeping it in its own effect
  // means switching to Arquivadas and typing in the search field take the same
  // path, so neither can end up reading a different query than the other.
  useEffect(() => {
    void refreshLibrary(listStatus, filter)
  }, [filter, listStatus, refreshLibrary])

  useEffect(() => {
    void refreshFacets()
  }, [refreshFacets])

  // The persisted preference wins over the provisional theme main.tsx painted
  // with. Under `system` the app keeps listening, so switching Windows to dark
  // while the window is open repaints it; under a pinned theme it does not
  // subscribe at all, and the choice cannot move underneath the user.
  const theme = snapshot.settings.theme
  useEffect(() => {
    applyTheme(theme)
    if (theme !== 'system') return
    return watchSystemTheme(() => applyTheme('system'))
  }, [theme])

  // Gestures that start outside the window — a tray item or a global
  // accelerator — have no return value, so Rust raises what the user must read.
  useEffect(() => {
    let disposed = false
    const unlisteners: UnlistenFn[] = []

    const attach = async () => {
      const subscriptions = await Promise.all([
        onNotice((message) => notify(message, 'neutral')),
        onExitRequested(() => setExitPending(true)),
      ])
      if (disposed) {
        for (const unlisten of subscriptions) unlisten()
        return
      }
      unlisteners.push(...subscriptions)
    }

    void attach()
    return () => {
      disposed = true
      for (const unlisten of unlisteners) unlisten()
    }
  }, [notify])

  const handleIdeaSaved = useCallback(
    async (ideaId: string) => {
      // A save always lands in the active library, so the list is refreshed for
      // that state regardless of which surface the user was looking at — and
      // with the filters dropped, because a new idea that lands outside the
      // current slice would look like a save that did not happen.
      await refreshLibrary('active', EMPTY_FILTER)
      setFilter(EMPTY_FILTER)
      try {
        setOpenIdea(await bridge.getIdea(ideaId))
        setRoute('library')
      } catch (error) {
        const message =
          error instanceof BridgeError
            ? error.message
            : 'A ideia foi salva, mas o detalhe não pôde ser aberto.'
        notify(message, 'error')
      }
    },
    [notify, refreshLibrary],
  )

  /** Turns a boundary rejection into a notice and swallows it, so a caller in an
   * event handler does not need its own try/catch around every action. */
  const reportFailure = useCallback(
    (error: unknown, fallback: string) => {
      notify(error instanceof BridgeError ? error.message : fallback, 'error')
    },
    [notify],
  )

  const createManualIdea = useCallback(
    async (title: string, text: string) => {
      try {
        const outcome = await bridge.createIdea({
          title: title.trim() === '' ? null : title,
          text,
          // One id per submission: a double-click on Save collapses to one idea
          // in the same ledger the quick flows use.
          operationId: crypto.randomUUID(),
        })
        await handleIdeaSaved(outcome.ideaId)
        notify('Ideia escrita e salva na biblioteca.', 'success')
      } catch (error) {
        reportFailure(error, 'A ideia não pôde ser salva.')
      }
    },
    [handleIdeaSaved, notify, reportFailure],
  )

  const saveIdeaEdits = useCallback(
    async (id: string, title: string, finalText: string) => {
      try {
        // Rust returns the row as written; rendering that instead of the draft is
        // what makes the confirmation honest.
        setOpenIdea(await bridge.updateIdea(id, title, finalText))
        await reloadCurrentList()
        notify('Alterações salvas.', 'success')
      } catch (error) {
        reportFailure(error, 'As alterações não pôderam ser salvas.')
        throw error
      }
    },
    [notify, reloadCurrentList, reportFailure],
  )

  const changeIdeaStatus = useCallback(
    async (id: string, status: IdeaStatus) => {
      try {
        setOpenIdea(await bridge.setIdeaStatus(id, status))
        await reloadCurrentList()
        notify(
          status === 'active'
            ? 'Ideia restaurada para a biblioteca.'
            : status === 'archived'
              ? 'Ideia arquivada. Ela continua inteira em Arquivadas.'
              : 'Ideia movida para a lixeira. Ainda pode ser restaurada.',
          'success',
        )
      } catch (error) {
        reportFailure(error, 'O estado desta ideia não pôde ser alterado.')
      }
    },
    [notify, reloadCurrentList, reportFailure],
  )

  const deleteIdea = useCallback(
    async (id: string) => {
      try {
        await bridge.deleteIdea(id)
        setOpenIdea(null)
        await reloadCurrentList()
        notify('Ideia excluída definitivamente.', 'success')
      } catch (error) {
        reportFailure(error, 'A ideia não pôde ser excluída.')
      }
    },
    [notify, reloadCurrentList, reportFailure],
  )

  const copyIdea = useCallback(
    async (id: string) => {
      try {
        await bridge.copyIdea(id)
        notify('Texto copiado.', 'success')
      } catch (error) {
        reportFailure(error, 'O texto não pôde ser copiado.')
      }
    },
    [notify, reportFailure],
  )

  // ---------------------------------------------------------------------------
  // CAP-AAT-organize
  // ---------------------------------------------------------------------------

  const setIdeaCollection = useCallback(
    async (id: string, collectionId: string | null) => {
      try {
        setOpenIdea(await bridge.setIdeaCollection(id, collectionId))
        await Promise.all([reloadCurrentList(), refreshFacets()])
      } catch (error) {
        reportFailure(error, 'A coleção desta ideia não pôde ser alterada.')
      }
    },
    [refreshFacets, reloadCurrentList, reportFailure],
  )

  const setIdeaTags = useCallback(
    async (id: string, tags: string[]) => {
      try {
        setOpenIdea(await bridge.setIdeaTags(id, tags))
        await Promise.all([reloadCurrentList(), refreshFacets()])
      } catch (error) {
        reportFailure(error, 'As tags desta ideia não puderam ser alteradas.')
      }
    },
    [refreshFacets, reloadCurrentList, reportFailure],
  )

  /**
   * Creating a collection rethrows on failure.
   *
   * The two call sites — the detail panel and the suggestion — chain a second
   * step onto it, and a swallowed rejection would let "criar e usar" file the
   * idea under a collection that does not exist.
   */
  const createCollection = useCallback(
    async (name: string): Promise<CollectionSummary> => {
      try {
        const created = await bridge.createCollection(name)
        await refreshFacets()
        notify(`Coleção “${created.name}” criada.`, 'success')
        return created
      } catch (error) {
        reportFailure(error, 'A coleção não pôde ser criada.')
        throw error
      }
    },
    [notify, refreshFacets, reportFailure],
  )

  const renameCollection = useCallback(
    async (id: string, name: string) => {
      try {
        await bridge.renameCollection(id, name)
        await Promise.all([refreshFacets(), reloadCurrentList()])
        notify('Coleção renomeada.', 'success')
      } catch (error) {
        reportFailure(error, 'A coleção não pôde ser renomeada.')
      }
    },
    [notify, refreshFacets, reloadCurrentList, reportFailure],
  )

  const setCollectionStatus = useCallback(
    async (id: string, status: 'active' | 'archived') => {
      try {
        await bridge.setCollectionStatus(id, status)
        await Promise.all([refreshFacets(), reloadCurrentList()])
        notify(
          status === 'archived'
            ? 'Coleção arquivada. As ideias dela continuam na biblioteca.'
            : 'Coleção restaurada.',
          'success',
        )
      } catch (error) {
        reportFailure(error, 'O estado desta coleção não pôde ser alterado.')
      }
    },
    [notify, refreshFacets, reloadCurrentList, reportFailure],
  )

  /**
   * The suggestion is offered only when a destination is already authorised.
   *
   * Consent belongs to a destination, not to a button: asking the model to
   * organise an idea sends that idea's text, so it goes through the same gate
   * `Explicar clipboard` does (AC-AAT-explain-02).
   */
  // ---------------------------------------------------------------------------
  // CAP-AAT-data
  // ---------------------------------------------------------------------------

  const [exportsDir, setExportsDir] = useState('')

  useEffect(() => {
    let cancelled = false
    void (async () => {
      try {
        const dir = await bridge.exportsDir()
        if (!cancelled) setExportsDir(dir)
      } catch {
        // The panel still works without it; the placeholder path is cosmetic.
      }
    })()
    return () => {
      cancelled = true
    }
  }, [])

  const removeIdeaAudio = useCallback(
    async (id: string) => {
      try {
        setOpenIdea(await bridge.removeIdeaAudio(id))
        await reloadCurrentList()
        notify('Áudio apagado. O texto desta ideia continua aqui.', 'success')
      } catch (error) {
        reportFailure(error, 'O áudio desta ideia não pôde ser apagado.')
      }
    },
    [notify, reloadCurrentList, reportFailure],
  )

  const exportLibrary = useCallback(async () => {
    try {
      const outcome = await bridge.exportLibrary()
      notify('Pacote gerado nesta máquina. Nada foi enviado.', 'success')
      return outcome
    } catch (error) {
      reportFailure(error, 'O pacote não pôde ser gerado.')
      throw error
    }
  }, [notify, reportFailure])

  /**
   * Restore rethrows: the panel renders the boundary's own sentence next to the
   * field, and a toast that disappears is not where a rejected package belongs.
   */
  const restoreLibrary = useCallback(
    async (path: string) => {
      const outcome = await bridge.restoreLibrary(path)
      await Promise.all([reloadCurrentList(), refreshFacets()])
      notify(
        outcome.conflicts.length === 0
          ? 'Restauração concluída.'
          : 'Restauração concluída, com itens divergentes listados e preservados.',
        'success',
      )
      return outcome
    },
    [notify, refreshFacets, reloadCurrentList],
  )

  const suggestionAvailable = snapshot.llm.configured && snapshot.llm.consentGranted
  const suggestUnavailableReason = !snapshot.llm.configured
    ? 'Configure um destino de linguagem para pedir sugestões.'
    : 'Autorize este destino uma vez em Explicar clipboard antes de pedir sugestões.'

  const capture = useCapture({
    initial: snapshot.quickFlow,
    onNotice: notify,
    onIdeaSaved: (ideaId) => void handleIdeaSaved(ideaId),
  })

  const explain = useExplain({
    initial: snapshot.quickFlow.explain,
    onNotice: notify,
    onIdeaSaved: (ideaId) => void handleIdeaSaved(ideaId),
  })

  const openCapture = useCallback(async () => {
    // Repeating the gesture while a flow owns the coordinator must only bring
    // the current job forward, never start a second one.
    if (capture.snapshot.active !== null) {
      if (capture.snapshot.busyReason) notify(capture.snapshot.busyReason, 'neutral')
      return
    }
    await capture.start()
  }, [capture, notify])

  // Routed through Rust so this button, the tray item and the accelerator all
  // consult the same coordinator: during a capture it reports the running job
  // instead of pretending the gesture was free (AC-AAT-experience-07).
  const openExplain = useCallback(async () => {
    await explain.open()
  }, [explain])

  const confirmExit = useCallback(async () => {
    try {
      await bridge.exitApp()
    } catch (error) {
      setExitPending(false)
      const message =
        error instanceof BridgeError ? error.message : 'Não foi possível encerrar o aplicativo.'
      notify(message, 'error')
    }
  }, [notify])

  const quickFlowBusy =
    capture.snapshot.active !== null || explain.snapshot.stage !== 'idle'

  const content = useMemo(() => {
    if (loading) return <LoadingView />
    if (loadError) return <BootFailureView message={loadError} />
    if (openIdea) {
      const idea = openIdea
      return (
        <IdeaDetail
          idea={idea}
          onBack={() => setOpenIdea(null)}
          onSave={(title, finalText) => saveIdeaEdits(idea.id, title, finalText)}
          onCopy={() => copyIdea(idea.id)}
          onSetStatus={(status) => changeIdeaStatus(idea.id, status)}
          onDelete={() => deleteIdea(idea.id)}
          collections={facets.collections}
          onSetCollection={(collectionId) => setIdeaCollection(idea.id, collectionId)}
          onSetTags={(tags) => setIdeaTags(idea.id, tags)}
          onCreateCollection={createCollection}
          onSuggest={
            suggestionAvailable ? () => bridge.suggestOrganisation(idea.id) : null
          }
          suggestUnavailableReason={suggestUnavailableReason}
          onLoadAudio={() => bridge.ideaAudio(idea.id)}
          onRemoveAudio={() => removeIdeaAudio(idea.id)}
        />
      )
    }
    if (route === 'collections') {
      return (
        <CollectionsWorkspace
          collections={facets.collections}
          loading={facetsLoading}
          error={facetsError}
          onReload={() => void refreshFacets()}
          onCreate={async (name) => {
            await createCollection(name)
          }}
          onRename={renameCollection}
          onSetStatus={setCollectionStatus}
          onOpenCollection={(id) => {
            setFilter({ ...EMPTY_FILTER, collection: id })
            setRoute('library')
          }}
        />
      )
    }
    if (route === 'settings') {
      return (
        <SettingsPage
          settings={snapshot.settings}
          hotkeys={snapshot.hotkeys}
          llm={snapshot.llm}
          onSettingsChanged={(settings, hotkeys) =>
            setSnapshot((current) => ({
              ...current,
              settings,
              hotkeys: hotkeys ?? current.hotkeys,
            }))
          }
          onLlmChanged={(llm) => setSnapshot((current) => ({ ...current, llm }))}
          onNotice={notify}
        >
          <DataSettings
            exportsDir={exportsDir}
            onExport={exportLibrary}
            onRestore={restoreLibrary}
            onCopyPath={async (path) => {
              try {
                await bridge.copyExportPath(path)
                notify('Caminho copiado.', 'success')
              } catch (error) {
                reportFailure(error, 'O caminho não pôde ser copiado.')
              }
            }}
            onReadLog={(limit) => bridge.logTail(limit)}
          />
        </SettingsPage>
      )
    }
    // Collections and Settings returned above; everything left maps to a
    // lifecycle state. The guard is what makes that a fact the compiler can see
    // rather than a convention two files apart have to keep agreeing on.
    if (listStatus === null) return null
    return (
      <LibraryWorkspace
        status={listStatus}
        ideas={ideas}
        loading={listLoading}
        error={listError}
        filter={filter}
        onFilterChange={setFilter}
        facets={facets}
        onReload={() => void reloadCurrentList()}
        onOpenCapture={() => void openCapture()}
        onCreate={createManualIdea}
        onOpenIdea={(id) => {
          void (async () => {
            try {
              setOpenIdea(await bridge.getIdea(id))
            } catch (error) {
              reportFailure(error, 'Não foi possível abrir esta ideia.')
            }
          })()
        }}
      />
    )
  }, [
    changeIdeaStatus,
    copyIdea,
    createCollection,
    createManualIdea,
    deleteIdea,
    exportLibrary,
    exportsDir,
    facets,
    facetsError,
    facetsLoading,
    filter,
    ideas,
    listError,
    listLoading,
    listStatus,
    loadError,
    loading,
    notify,
    openCapture,
    openIdea,
    refreshFacets,
    reloadCurrentList,
    removeIdeaAudio,
    renameCollection,
    reportFailure,
    restoreLibrary,
    route,
    saveIdeaEdits,
    setCollectionStatus,
    setIdeaCollection,
    setIdeaTags,
    snapshot,
    suggestUnavailableReason,
    suggestionAvailable,
  ])

  return (
    <>
      <AppShell
        route={route}
        onNavigate={(next) => {
          setOpenIdea(null)
          // The filters belong to the list they were set on. Carrying them into
          // Arquivadas would greet the user with an empty slice they did not ask
          // for — and one whose cause is off screen.
          setFilter(EMPTY_FILTER)
          setRoute(next)
        }}
        onOpenCapture={() => void openCapture()}
        onOpenExplain={() => void openExplain()}
        captureHotkey={snapshot.settings.captureHotkey}
        explainHotkey={snapshot.settings.explainHotkey}
        hotkeys={snapshot.hotkeys}
        providers={snapshot.providers}
        libraryCount={libraryCount}
        quickFlowBusy={quickFlowBusy}
      >
        {content}
      </AppShell>

      <CaptureOverlay controller={capture} />

      <FileDropHint busy={quickFlowBusy} />

      <ExplainOverlay
        controller={explain}
        onOpenSettings={() => {
          void explain.cancel()
          setOpenIdea(null)
          setRoute('settings')
        }}
      />

      {exitPending ? (
        <ExitConfirm
          onKeepWorking={() => setExitPending(false)}
          onExit={() => void confirmExit()}
        />
      ) : null}

      <SystemFeedback notices={notices} />
    </>
  )
}

interface ExitConfirmProps {
  onKeepWorking: () => void
  onExit: () => void
}

/**
 * Exit while a capture or a save is still running (AC-AAT-standalone-02).
 *
 * The tray cannot terminate the process on its own: it asks here, and only the
 * confirmation reaches `app_exit`, which discards the temporary audio before
 * the process ends. Saying so plainly matters — the recording is lost, not
 * parked.
 */
function ExitConfirm({ onKeepWorking, onExit }: ExitConfirmProps) {
  return (
    <div className="modal-backdrop">
      <div
        className="modal"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="exit-confirm-title"
        data-testid="exit-confirm"
      >
        <div className="modal-content">
          <h2 id="exit-confirm-title">Encerrar com um trabalho em andamento?</h2>
          <p className="lede">
            Há uma captura ou um salvamento em curso. Sair agora descarta o áudio
            temporário desta captura; nada que já esteja salvo na biblioteca é afetado.
          </p>
        </div>
        <div className="modal-actions">
          <button
            type="button"
            className="button"
            onClick={onKeepWorking}
            data-testid="exit-keep-working"
          >
            Continuar no aplicativo
          </button>
          <button
            type="button"
            className="button danger"
            onClick={onExit}
            data-testid="exit-confirm-accept"
          >
            Sair mesmo assim
          </button>
        </div>
      </div>
    </div>
  )
}

function LoadingView() {
  return (
    <section className="view">
      <div className="system-state">
        <div className="skeleton" aria-hidden="true">
          <div className="skeleton-line" />
          <div className="skeleton-line" />
          <div className="skeleton-line" />
        </div>
        <p className="sr-only" role="status">
          Carregando a biblioteca local
        </p>
      </div>
    </section>
  )
}

function BootFailureView({ message }: { message: string }) {
  return (
    <section className="view">
      <div className="system-state">
        <div className="empty-inner">
          <div className="empty-glyph" aria-hidden="true">
            !
          </div>
          <h2>O aplicativo não conseguiu iniciar o núcleo local</h2>
          <p role="alert" data-testid="boot-failure">
            {message}
          </p>
          <div className="empty-actions">
            <button
              type="button"
              className="button primary"
              onClick={() => window.location.reload()}
            >
              Tentar novamente
            </button>
          </div>
        </div>
      </div>
    </section>
  )
}

