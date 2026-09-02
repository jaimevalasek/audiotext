import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { act } from 'react'
import { ExplainOverlay } from './ExplainOverlay'
import { useExplain } from './useExplain'
import type { ExplainSnapshot, QuickFlowSnapshot } from '../../lib/types'

// The Rust boundary is mocked; these tests prove the React half of the explain
// contract — what is shown before sending, that generated text is inert, and
// that every failure keeps the source. Evidence that the real clipboard, key,
// URL policy and provider work lives in src-tauri/tests/llm_boundary.rs and
// tests/e2e/explain.e2e.ts.
const flowHandlers: Array<(snapshot: QuickFlowSnapshot) => void> = []

vi.mock('../../lib/bridge', async () => {
  const actual = await vi.importActual<typeof import('../../lib/bridge')>('../../lib/bridge')
  return {
    BridgeError: actual.BridgeError,
    bridge: {
      requestExplain: vi.fn(),
      confirmExplain: vi.fn(),
      regenerateExplain: vi.fn(),
      cancelExplain: vi.fn(),
      copyExplanation: vi.fn(),
      saveExplanation: vi.fn(),
    },
    onQuickFlowChange: vi.fn(async (handler: (snapshot: QuickFlowSnapshot) => void) => {
      flowHandlers.push(handler)
      return () => {}
    }),
  }
})

const { bridge, BridgeError } = await import('../../lib/bridge')

const SOURCE = 'Cláusula 4.2 — o prazo de rescisão é de 30 dias corridos.'
const DESTINATION = 'Provedor (api.exemplo.com) · modelo-x'

const IDLE_EXPLAIN: ExplainSnapshot = {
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
}

function explain(overrides: Partial<ExplainSnapshot>): ExplainSnapshot {
  return {
    ...IDLE_EXPLAIN,
    sourcePreview: SOURCE,
    sourceChars: SOURCE.length,
    destination: DESTINATION,
    ...overrides,
  }
}

function flow(snapshot: ExplainSnapshot): QuickFlowSnapshot {
  return {
    active: snapshot.stage === 'idle' ? null : 'explain',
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
    explain: snapshot,
    busyReason: null,
  }
}

const notices: Array<{ message: string; tone: string }> = []
const savedIdeas: string[] = []

function Harness({ initial }: { initial: ExplainSnapshot }) {
  const controller = useExplain({
    initial,
    onNotice: (message, tone) => notices.push({ message, tone }),
    onIdeaSaved: (ideaId) => savedIdeas.push(ideaId),
  })
  return <ExplainOverlay controller={controller} onOpenSettings={() => {}} />
}

/** Pushes a coordinator broadcast, the way Rust does on every transition. */
async function broadcast(snapshot: ExplainSnapshot) {
  await act(async () => {
    for (const handler of flowHandlers) handler(flow(snapshot))
  })
}

beforeEach(() => {
  flowHandlers.length = 0
  notices.length = 0
  savedIdeas.length = 0
})

describe('explain preview', () => {
  // AC-AAT-explain-02: the snapshot and its destination are on screen before
  // anything is sent, and the first use says so.
  it('shows the text, the destination and that nothing has been sent yet', async () => {
    render(<Harness initial={explain({ stage: 'preview' })} />)

    expect(screen.getByTestId('explain-source')).toHaveTextContent(SOURCE)
    expect(screen.getByTestId('explain-destination')).toHaveTextContent(DESTINATION)
    expect(screen.getByText('Primeiro envio para este destino')).toBeInTheDocument()
    expect(screen.getByText('Nada foi enviado ainda. Você decide.')).toBeInTheDocument()
  })

  // AC-AAT-explain-02: Cancel is not presented as a recall.
  it('states before sending that Cancel does not retrieve transmitted text', () => {
    render(<Harness initial={explain({ stage: 'preview' })} />)

    expect(screen.getByTestId('explain-transmission-warning')).toHaveTextContent(
      /não recolhe.*o que já foi transmitido/i,
    )
  })

  it('says how much of a long snapshot is being shown', () => {
    render(
      <Harness
        initial={explain({ stage: 'preview', previewTruncated: true, sourceChars: 18_432 })}
      />,
    )

    expect(screen.getByText(/primeiros 2\.000 de 18\.432 caracteres/)).toBeInTheDocument()
  })

  it('sends only when asked, carrying the trusted-mode choice', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.confirmExplain).mockResolvedValue(
      flow(explain({ stage: 'generating', trustedMode: true })),
    )
    render(<Harness initial={explain({ stage: 'preview' })} />)

    expect(bridge.confirmExplain).not.toHaveBeenCalled()

    await user.click(screen.getByTestId('explain-remember'))
    await user.click(screen.getByTestId('explain-send'))

    expect(bridge.confirmExplain).toHaveBeenCalledWith(true)
  })

  it('cancels without sending', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.cancelExplain).mockResolvedValue(flow(IDLE_EXPLAIN))
    render(<Harness initial={explain({ stage: 'preview' })} />)

    await user.click(screen.getByTestId('explain-cancel'))

    expect(bridge.cancelExplain).toHaveBeenCalledTimes(1)
    expect(bridge.confirmExplain).not.toHaveBeenCalled()
    await waitFor(() =>
      expect(screen.queryByTestId('explain-overlay')).not.toBeInTheDocument(),
    )
  })
})

describe('explain generating', () => {
  // AC-AAT-explain-02: trusted mode removes the click, not the destination.
  it('keeps the destination and Cancel visible while the request is out', () => {
    render(<Harness initial={explain({ stage: 'generating', trustedMode: true })} />)

    expect(screen.getByTestId('explain-destination')).toHaveTextContent(DESTINATION)
    expect(screen.getByTestId('explain-cancel')).toBeEnabled()
  })

  it('changes what Cancel promises once the text has actually left', async () => {
    render(<Harness initial={explain({ stage: 'generating', transmitted: false })} />)
    expect(screen.getByText('Preparando o envio.')).toBeInTheDocument()

    await broadcast(explain({ stage: 'generating', transmitted: true }))

    expect(
      screen.getByText(/já foi enviado.*não recolhe o envio/i),
    ).toBeInTheDocument()
  })
})

describe('explain result', () => {
  const RESULT = explain({
    stage: 'result',
    result: {
      explanation: 'A cláusula permite encerrar o contrato avisando com 30 dias.',
      generatedBy: DESTINATION,
    },
  })

  // AC-AAT-explain-04: labelled as generated, separated from the source, with
  // all three actions.
  it('labels the answer as generated and keeps the source beside it', () => {
    render(<Harness initial={RESULT} />)

    expect(screen.getByTestId('explain-provenance')).toHaveTextContent(
      `Gerado por ${DESTINATION}`,
    )
    expect(screen.getByTestId('explain-explanation')).toHaveTextContent(
      RESULT.result!.explanation,
    )
    expect(screen.getByTestId('explain-source')).toHaveTextContent(SOURCE)
    for (const action of ['explain-regenerate', 'explain-copy', 'explain-save']) {
      expect(screen.getByTestId(action)).toBeEnabled()
    }
  })

  /**
   * AC-AAT-explain-03. The provider answers with markup and an event handler;
   * the app must produce those characters as text and nothing else — no element,
   * no navigation, no execution.
   */
  it('renders a hostile answer as inert text', () => {
    const hostile = '<script>alert(1)</script> clique <a href="http://x">aqui</a>'
    const { container } = render(
      <Harness
        initial={explain({
          stage: 'result',
          result: { explanation: hostile, generatedBy: DESTINATION },
        })}
      />,
    )

    const rendered = screen.getByTestId('explain-explanation')
    expect(rendered).toHaveTextContent(hostile)
    expect(rendered.querySelector('script')).toBeNull()
    expect(rendered.querySelector('a')).toBeNull()
    expect(rendered.querySelector('img')).toBeNull()
    expect(container.innerHTML).not.toContain('<script>')
  })

  it('renders a hostile source as inert text too', () => {
    const hostile = '<img src=x onerror="alert(1)">'
    render(
      <Harness
        initial={explain({
          stage: 'result',
          sourcePreview: hostile,
          result: { explanation: 'Explicação.', generatedBy: DESTINATION },
        })}
      />,
    )

    const source = screen.getByTestId('explain-source')
    expect(source).toHaveTextContent(hostile)
    expect(source.querySelector('img')).toBeNull()
  })

  it('copies the explanation, not the source', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.copyExplanation).mockResolvedValue(undefined)
    render(<Harness initial={RESULT} />)

    await user.click(screen.getByTestId('explain-copy'))

    expect(bridge.copyExplanation).toHaveBeenCalledTimes(1)
    await waitFor(() =>
      expect(notices).toContainEqual({ message: 'Explicação copiada', tone: 'success' }),
    )
  })

  // AC-AAT-experience-07: repeated Save clicks reuse one operation id, so Rust
  // can collapse them into a single idea.
  it('saves once even when the button is pressed repeatedly', async () => {
    const user = userEvent.setup()
    let resolveSave: (() => void) | null = null
    vi.mocked(bridge.saveExplanation).mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveSave = () => resolve({ ideaId: 'idea-9', created: true, clipboardUpdated: false })
        }),
    )
    render(<Harness initial={RESULT} />)

    await user.click(screen.getByTestId('explain-save'))
    await user.click(screen.getByTestId('explain-save'))

    expect(bridge.saveExplanation).toHaveBeenCalledTimes(1)

    await act(async () => {
      resolveSave?.()
    })
    await waitFor(() => expect(savedIdeas).toEqual(['idea-9']))
  })

  it('asks again with the same snapshot instead of re-reading the clipboard', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.regenerateExplain).mockResolvedValue(flow(explain({ stage: 'generating' })))
    render(<Harness initial={RESULT} />)

    await user.click(screen.getByTestId('explain-regenerate'))

    expect(bridge.regenerateExplain).toHaveBeenCalledTimes(1)
    expect(bridge.requestExplain).not.toHaveBeenCalled()
  })
})

describe('explain failure', () => {
  // AC-AAT-explain-05: the source survives, nothing partial was created, and
  // the recovery matches the failure.
  it('keeps the source and says nothing was created', () => {
    render(
      <Harness
        initial={explain({
          stage: 'failed',
          failure: {
            code: 'llm_rate_limited',
            message: 'O provedor recusou por excesso de requisições.',
            transmitted: true,
          },
        })}
      />,
    )

    expect(screen.getByTestId('explain-source')).toHaveTextContent(SOURCE)
    expect(screen.getByTestId('explain-failure-note')).toHaveTextContent(
      /Nenhuma ideia foi criada/,
    )
    expect(screen.getByTestId('explain-retry')).toBeEnabled()
  })

  it('distinguishes a failure before the send from one after it', () => {
    const { unmount } = render(
      <Harness
        initial={explain({
          stage: 'failed',
          failure: {
            code: 'llm_key_missing',
            message: 'Nenhuma chave foi salva para este provedor.',
            transmitted: false,
          },
        })}
      />,
    )
    expect(screen.getByTestId('explain-failure-note')).toHaveTextContent(
      /Nada saiu desta máquina/,
    )
    unmount()

    render(
      <Harness
        initial={explain({
          stage: 'failed',
          failure: {
            code: 'llm_timeout',
            message: 'O provedor não respondeu dentro do tempo limite.',
            transmitted: true,
          },
        })}
      />,
    )
    expect(screen.getByTestId('explain-failure-note')).toHaveTextContent(
      /já havia sido enviado/,
    )
  })

  // A missing key is not fixed by trying again; the offer has to be Settings.
  it('offers Settings for the failures that only Settings can fix', () => {
    render(
      <Harness
        initial={explain({
          stage: 'failed',
          failure: {
            code: 'llm_unauthorized',
            message: 'O provedor recusou a chave configurada.',
            transmitted: true,
          },
        })}
      />,
    )

    expect(screen.getByTestId('explain-open-settings')).toBeInTheDocument()
  })

  it('does not offer Settings for a transient provider failure', () => {
    render(
      <Harness
        initial={explain({
          stage: 'failed',
          failure: {
            code: 'llm_rate_limited',
            message: 'O provedor recusou por excesso de requisições.',
            transmitted: true,
          },
        })}
      />,
    )

    expect(screen.queryByTestId('explain-open-settings')).not.toBeInTheDocument()
  })

  it('reports a refused retry without losing the failure card', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.regenerateExplain).mockRejectedValue(
      new BridgeError('llm_unreachable', 'Não foi possível alcançar o endpoint configurado.'),
    )
    render(
      <Harness
        initial={explain({
          stage: 'failed',
          failure: {
            code: 'llm_unreachable',
            message: 'Não foi possível alcançar o endpoint configurado.',
            transmitted: false,
          },
        })}
      />,
    )

    await user.click(screen.getByTestId('explain-retry'))

    await waitFor(() =>
      expect(notices).toContainEqual({
        message: 'Não foi possível alcançar o endpoint configurado.',
        tone: 'error',
      }),
    )
    expect(screen.getByTestId('explain-failure')).toBeInTheDocument()
  })
})
