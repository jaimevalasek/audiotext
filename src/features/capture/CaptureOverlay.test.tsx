import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { act } from 'react'
import { CaptureOverlay } from './CaptureOverlay'
import { useCapture } from './useCapture'
import type { QuickFlowSnapshot } from '../../lib/types'

// The Rust boundary is mocked; these tests prove the React half of the capture
// contract. Evidence that the real audio, model and clipboard work lives in
// src-tauri/tests/capture_flow.rs and tests/e2e/capture.e2e.ts.
const flowHandlers: Array<(snapshot: QuickFlowSnapshot) => void> = []

vi.mock('../../lib/bridge', async () => {
  const actual = await vi.importActual<typeof import('../../lib/bridge')>('../../lib/bridge')
  return {
    BridgeError: actual.BridgeError,
    bridge: {
      startCapture: vi.fn(),
      stopCapture: vi.fn(),
      cancelCapture: vi.fn(),
      discardCapture: vi.fn(),
      retryTranscription: vi.fn(),
      copyCapture: vi.fn(),
      insertCapture: vi.fn(),
      saveCapture: vi.fn(),
      installModels: vi.fn(),
    },
    onQuickFlowChange: vi.fn(async (handler: (snapshot: QuickFlowSnapshot) => void) => {
      flowHandlers.push(handler)
      return () => {}
    }),
    onCaptureLevel: vi.fn(async () => () => {}),
  }
})

const { BridgeError, bridge } = await import('../../lib/bridge')

const IDLE: QuickFlowSnapshot = {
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
}

const RECORDING: QuickFlowSnapshot = {
  active: 'capture',
  capture: {
    ...IDLE.capture,
    stage: 'recording',
    elapsedMs: 18_000,
    level: 0.6,
    deviceName: 'Microfone principal',
  },
  explain: IDLE.explain,
  busyReason: null,
}

const RAW = 'criar uma entrada rápida por voz que preserve a transcrição bruta'

const RESULT: QuickFlowSnapshot = {
  active: 'capture',
  capture: {
    ...IDLE.capture,
    stage: 'result',
    elapsedMs: 18_000,
    deviceName: 'Microfone principal',
    canInsert: true,
    result: {
      rawTranscript: RAW,
      finalText: RAW,
      durationMs: 18_000,
      language: 'pt-BR',
      audioAvailable: true,
    },
  },
  explain: IDLE.explain,
  busyReason: null,
}

function failure(code: 'model_missing' | 'microphone_permission_denied', retryable: boolean) {
  return {
    ...IDLE,
    active: 'capture' as const,
    capture: {
      ...IDLE.capture,
      stage: 'failed' as const,
      failure: { code, message: 'Mensagem de recuperação', retryable },
    },
  }
}

const notices: Array<{ message: string; tone: string }> = []
const savedIds: string[] = []

function Harness({ initial }: { initial: QuickFlowSnapshot }) {
  const controller = useCapture({
    initial,
    onNotice: (message, tone) => notices.push({ message, tone }),
    onIdeaSaved: (id) => savedIds.push(id),
  })
  return <CaptureOverlay controller={controller} />
}

/** Pushes a coordinator broadcast, the way Rust does at every transition. */
async function pushSnapshot(snapshot: QuickFlowSnapshot) {
  await act(async () => {
    for (const handler of flowHandlers) handler(snapshot)
  })
}

beforeEach(() => {
  flowHandlers.length = 0
  notices.length = 0
  savedIds.length = 0
})

describe('CaptureOverlay', () => {
  it('renders nothing while the coordinator is idle', () => {
    render(<Harness initial={IDLE} />)
    expect(screen.queryByTestId('capture-overlay')).not.toBeInTheDocument()
  })

  // AC-AAT-capture-01: recording is never silent — device, elapsed time, level
  // and both Stop and Cancel are visible.
  it('shows an unambiguous recording state with device, clock, level and both exits', () => {
    render(<Harness initial={RECORDING} />)

    expect(screen.getByRole('dialog', { name: 'Capturando ideia' })).toBeInTheDocument()
    expect(screen.getByTestId('record-time')).toHaveTextContent('00:18')
    expect(screen.getByText(/Microfone principal/)).toBeInTheDocument()
    expect(screen.getByRole('img', { name: /Nível do microfone/ })).toBeInTheDocument()
    expect(screen.getByTestId('stop-capture')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Cancelar' })).toBeInTheDocument()
  })

  it('states the remaining time against the five minute ceiling', () => {
    render(<Harness initial={RECORDING} />)
    expect(screen.getByText(/resta 04:42 do limite de 5 minutos/)).toBeInTheDocument()
  })

  // AC-AAT-capture-02: cancelling asks first and then discards.
  it('confirms before discarding a recording', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.cancelCapture).mockResolvedValue(IDLE)
    render(<Harness initial={RECORDING} />)

    await user.click(screen.getByRole('button', { name: 'Cancelar' }))
    expect(screen.getByTestId('discard-confirm')).toBeInTheDocument()
    expect(bridge.cancelCapture).not.toHaveBeenCalled()

    await user.click(screen.getByTestId('confirm-discard'))
    expect(bridge.cancelCapture).toHaveBeenCalledTimes(1)
    expect(notices.at(-1)?.message).toBe('Gravação descartada')
  })

  it('keeps the recording when the confirmation is dismissed', async () => {
    const user = userEvent.setup()
    render(<Harness initial={RECORDING} />)

    await user.click(screen.getByRole('button', { name: 'Cancelar' }))
    await user.click(screen.getByRole('button', { name: 'Continuar' }))

    expect(screen.queryByTestId('discard-confirm')).not.toBeInTheDocument()
    expect(bridge.cancelCapture).not.toHaveBeenCalled()
  })

  // AC-AAT-capture-03: editing the final text never touches the raw transcript.
  it('keeps the raw transcript read-only while the final text is edited', async () => {
    const user = userEvent.setup()
    render(<Harness initial={IDLE} />)
    await pushSnapshot(RESULT)

    const editor = screen.getByTestId('final-text')
    expect(editor).toHaveValue(RAW)

    await user.clear(editor)
    await user.type(editor, 'Texto corrigido por mim')

    expect(editor).toHaveValue('Texto corrigido por mim')
    expect(screen.getByTestId('raw-transcript')).toHaveTextContent(RAW)
  })

  // AC-AAT-capture-04: three distinct actions with three distinct effects.
  it('copies without saving', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.copyCapture).mockResolvedValue(undefined)
    render(<Harness initial={IDLE} />)
    await pushSnapshot(RESULT)

    await user.click(screen.getByTestId('capture-copy'))

    expect(bridge.copyCapture).toHaveBeenCalledWith(RAW)
    expect(bridge.saveCapture).not.toHaveBeenCalled()
    expect(savedIds).toHaveLength(0)
  })

  // AC-AAT-capture-07: insertion is a separate explicit action after review;
  // it never persists and repeated clicks while pending cannot duplicate it.
  it('inserts once through the prior-field command and locks repeated actions', async () => {
    const user = userEvent.setup()
    let resolveInsert: () => void = () => {}
    vi.mocked(bridge.insertCapture).mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          resolveInsert = resolve
        }),
    )
    render(<Harness initial={IDLE} />)
    await pushSnapshot(RESULT)

    const insert = screen.getByTestId('capture-insert')
    await user.click(insert)
    expect(insert).toBeDisabled()
    await user.click(insert)

    expect(bridge.insertCapture).toHaveBeenCalledTimes(1)
    expect(bridge.insertCapture).toHaveBeenCalledWith(RAW)
    expect(bridge.saveCapture).not.toHaveBeenCalled()

    await act(async () => resolveInsert())
    expect(notices.at(-1)?.message).toBe('Texto inserido no campo anterior')
  })

  // AC-AAT-capture-08: no validated external editable target means no
  // injection attempt; Copy remains the recovery path.
  it('disables insertion when capture did not retain a safe external target', async () => {
    render(<Harness initial={IDLE} />)
    await pushSnapshot({
      ...RESULT,
      capture: { ...RESULT.capture, canInsert: false },
    })

    expect(screen.getByTestId('capture-insert')).toBeDisabled()
    expect(screen.getByTestId('capture-copy')).toBeEnabled()
    expect(screen.getByTestId('capture-insert-hint')).toHaveTextContent(
      /inicie a captura por atalho/i,
    )
  })

  it('keeps the clipboard fallback message visible when Windows denies insertion', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.insertCapture).mockRejectedValue(
      new BridgeError(
        'text_insertion_failed',
        'O Windows não permitiu inserir. O texto continua copiado.',
      ),
    )
    render(<Harness initial={IDLE} />)
    await pushSnapshot(RESULT)

    await user.click(screen.getByTestId('capture-insert'))

    expect(notices.at(-1)).toEqual({
      message: 'O Windows não permitiu inserir. O texto continua copiado.',
      tone: 'error',
    })
    expect(screen.getByTestId('capture-result')).toBeInTheDocument()
  })

  it('saves without touching the clipboard', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.saveCapture).mockResolvedValue({
      ideaId: 'idea-1',
      created: true,
      clipboardUpdated: false,
    })
    render(<Harness initial={IDLE} />)
    await pushSnapshot(RESULT)

    await user.click(screen.getByTestId('capture-save'))

    await waitFor(() => expect(savedIds).toEqual(['idea-1']))
    expect(vi.mocked(bridge.saveCapture).mock.calls[0]?.[0]).toMatchObject({
      finalText: RAW,
      copyToClipboard: false,
      keepAudio: false,
    })
    expect(bridge.copyCapture).not.toHaveBeenCalled()
  })

  it('asks Copy & Save to persist before writing the clipboard', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.saveCapture).mockResolvedValue({
      ideaId: 'idea-2',
      created: true,
      clipboardUpdated: true,
    })
    render(<Harness initial={IDLE} />)
    await pushSnapshot(RESULT)

    await user.click(screen.getByTestId('capture-copy-save'))

    await waitFor(() => expect(savedIds).toEqual(['idea-2']))
    expect(vi.mocked(bridge.saveCapture).mock.calls[0]?.[0]).toMatchObject({
      copyToClipboard: true,
    })
    expect(notices.at(-1)?.message).toBe('Ideia salva e copiada')
  })

  // AC-AAT-experience-07: repeated clicks during persistence must not create a
  // second idea, so the same operation id is reused and the actions lock.
  it('reuses one operation id and blocks repeated persistence clicks', async () => {
    const user = userEvent.setup()
    let resolveSave: (value: {
      ideaId: string
      created: boolean
      clipboardUpdated: boolean
    }) => void = () => {}
    vi.mocked(bridge.saveCapture).mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveSave = resolve
        }),
    )

    render(<Harness initial={IDLE} />)
    await pushSnapshot(RESULT)

    await user.click(screen.getByTestId('capture-save'))
    expect(screen.getByTestId('capture-save')).toBeDisabled()
    await user.click(screen.getByTestId('capture-copy-save'))

    expect(bridge.saveCapture).toHaveBeenCalledTimes(1)

    await act(async () => {
      resolveSave({ ideaId: 'idea-3', created: true, clipboardUpdated: false })
    })
    await waitFor(() => expect(savedIds).toEqual(['idea-3']))
  })

  it('refuses to persist an emptied transcript', async () => {
    const user = userEvent.setup()
    render(<Harness initial={IDLE} />)
    await pushSnapshot(RESULT)

    await user.clear(screen.getByTestId('final-text'))

    expect(screen.getByTestId('capture-save')).toBeDisabled()
    expect(screen.getByTestId('capture-copy-save')).toBeDisabled()
    expect(screen.getByTestId('capture-copy')).toBeDisabled()
  })

  // F6 / AC-AAT-data-01: audio is discarded unless Keep is explicitly chosen.
  it('defaults Keep to off and carries the choice into the save request', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.saveCapture).mockResolvedValue({
      ideaId: 'idea-4',
      created: true,
      clipboardUpdated: false,
    })
    render(<Harness initial={IDLE} />)
    await pushSnapshot(RESULT)

    const keep = screen.getByTestId('keep-audio')
    expect(keep).not.toBeChecked()

    await user.click(keep)
    await user.click(screen.getByTestId('capture-save'))

    await waitFor(() => expect(savedIds).toEqual(['idea-4']))
    expect(vi.mocked(bridge.saveCapture).mock.calls[0]?.[0]).toMatchObject({ keepAudio: true })
  })

  it('disables Keep when the temporary audio is already gone', async () => {
    render(<Harness initial={IDLE} />)
    await pushSnapshot({
      ...RESULT,
      capture: {
        ...RESULT.capture,
        result: { ...RESULT.capture.result!, audioAvailable: false },
      },
    })

    expect(screen.getByTestId('keep-audio')).toBeDisabled()
    expect(screen.getByText(/áudio temporário já não está disponível/)).toBeInTheDocument()
  })

  // AC-AAT-capture-05 / -06: a failure names the cause and offers a valid
  // action, and never presents a partial item as complete.
  it('offers Retry only while the temporary audio survives', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.retryTranscription).mockResolvedValue(IDLE)
    render(<Harness initial={IDLE} />)
    await pushSnapshot(failure('model_missing', true))

    expect(screen.getByRole('alert')).toHaveTextContent('Nenhum item parcial foi criado')
    expect(screen.getByText('Mensagem de recuperação')).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Tentar novamente' }))
    expect(bridge.retryTranscription).toHaveBeenCalledTimes(1)
  })

  it('offers a new recording when the audio is gone', async () => {
    render(<Harness initial={IDLE} />)
    await pushSnapshot(failure('microphone_permission_denied', false))

    expect(screen.getByRole('button', { name: 'Gravar novamente' })).toBeInTheDocument()
    expect(screen.queryByRole('button', { name: 'Tentar novamente' })).not.toBeInTheDocument()
    expect(screen.getByRole('alert')).toHaveTextContent('áudio temporário já foi removido')
  })

  // AC-AAT-capture-06: "model missing" names the cause and offers installing it
  // — with the download size stated — instead of a dead end.
  it('offers a consented model download when the transcriber is missing', async () => {
    const user = userEvent.setup()
    vi.mocked(bridge.installModels).mockResolvedValue(undefined)
    render(<Harness initial={IDLE} />)
    await pushSnapshot(failure('model_missing', true))

    const install = screen.getByTestId('install-models')
    expect(install).toHaveTextContent('190 MB')

    await user.click(install)

    await waitFor(() => expect(bridge.installModels).toHaveBeenCalledWith(true))
    expect(notices.map((notice) => notice.message)).toContain(
      'Transcritor local instalado e verificado',
    )
  })

  it('does not offer a download for failures a download cannot fix', async () => {
    render(<Harness initial={IDLE} />)
    await pushSnapshot(failure('microphone_permission_denied', false))
    expect(screen.queryByTestId('install-models')).not.toBeInTheDocument()
  })

  it('asks to discard instead of closing silently on Escape', async () => {
    const user = userEvent.setup()
    render(<Harness initial={RECORDING} />)

    await user.keyboard('{Escape}')

    expect(screen.getByTestId('discard-confirm')).toBeInTheDocument()
    expect(screen.getByTestId('capture-overlay')).toBeInTheDocument()
  })
})
