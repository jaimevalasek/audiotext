import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { QuickFlowSnapshot } from '../../lib/types'
import { DictationOverlay } from './DictationOverlay'

const native = vi.hoisted(() => ({
  handlers: new Map<string, (event: { payload: unknown }) => void>(),
  invoke: vi.fn(),
  unlisten: vi.fn(),
}))
vi.mock('@tauri-apps/api/core', () => ({ invoke: native.invoke }))
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    native.handlers.set(name, handler)
    return native.unlisten
  }),
}))

function snapshot(stage: string) {
  return { active: stage === 'idle' ? null : 'capture', capture: { stage, elapsedMs: 0 } } as QuickFlowSnapshot
}

function emit(name: string, payload: unknown) {
  act(() => native.handlers.get(name)?.({ payload }))
}

beforeEach(() => {
  vi.clearAllMocks()
  native.handlers.clear()
  native.invoke.mockResolvedValue(snapshot('idle'))
})

async function mountRecording() {
  render(<DictationOverlay />)
  await waitFor(() => expect(native.invoke).toHaveBeenCalledWith('dictation_ready'))
  emit('dictation://state', snapshot('recording'))
}

describe('global dictation indicator', () => {
  it('renders silence flat and moves only from actual microphone samples', async () => {
    await mountRecording()
    expect(screen.getByRole('meter')).toHaveAttribute('aria-valuenow', '0')
    expect(screen.getAllByTestId('dictation-bar').every((bar) => bar.style.height === '3px')).toBe(true)
    emit('capture://level', { level: 0.64, elapsedMs: 12500 })
    expect(screen.getByRole('meter')).toHaveAttribute('aria-valuenow', '64')
    expect(screen.getByText('00:12')).toBeInTheDocument()
    expect(screen.getAllByTestId('dictation-bar').at(-1)?.style.height).not.toBe('3px')
  })

  it('replaces waveform with indeterminate processing and ignores late audio events', async () => {
    await mountRecording()
    emit('dictation://state', snapshot('transcribing'))
    expect(screen.queryByRole('meter')).not.toBeInTheDocument()
    expect(screen.getByRole('progressbar')).not.toHaveAttribute('aria-valuenow')
    expect(screen.getByRole('status')).toHaveTextContent('Processando áudio')
    emit('capture://level', { level: 1, elapsedMs: 90000 })
    expect(screen.queryByText('01:30')).not.toBeInTheDocument()
    expect(screen.queryByRole('button')).not.toBeInTheDocument()
  })

  it('sends stop once and leaves transcription and insertion to Rust', async () => {
    await mountRecording()
    native.invoke.mockImplementation(() => new Promise(() => {}))
    fireEvent.click(screen.getByRole('button', { name: 'Concluir ditado' }))
    expect(native.invoke).toHaveBeenCalledWith('capture_stop')
    expect(screen.queryByRole('button')).not.toBeInTheDocument()
    expect(native.invoke.mock.calls.filter(([name]) => name === 'capture_stop')).toHaveLength(1)
  })

  it('cancels through native coordinator without requesting insertion', async () => {
    await mountRecording()
    fireEvent.click(screen.getByRole('button', { name: 'Cancelar ditado' }))
    await waitFor(() => expect(native.invoke).toHaveBeenCalledWith('dictation_cancel'))
    expect(native.invoke).not.toHaveBeenCalledWith('capture_insert')
  })

  it('does not let an older hydration response overwrite a recording event', async () => {
    let resolve!: (value: QuickFlowSnapshot) => void
    native.invoke.mockReturnValue(new Promise<QuickFlowSnapshot>((done) => { resolve = done }))
    render(<DictationOverlay />)
    await waitFor(() => expect(native.invoke).toHaveBeenCalledWith('dictation_ready'))
    emit('dictation://state', snapshot('recording'))
    await act(async () => resolve(snapshot('idle')))
    expect(screen.getByRole('status')).toHaveTextContent('Ouvindo você')
  })

  it('cleans up subscriptions and reports command failures', async () => {
    const view = render(<DictationOverlay />)
    await waitFor(() => expect(native.invoke).toHaveBeenCalledWith('dictation_ready'))
    emit('dictation://state', snapshot('recording'))
    native.invoke.mockRejectedValueOnce(new Error('IPC unavailable'))
    fireEvent.click(screen.getByRole('button', { name: 'Concluir ditado' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Tente novamente')
    view.unmount()
    expect(native.unlisten).toHaveBeenCalledTimes(2)
  })

  it('keeps failed insertion in the floating indicator and can copy the retained text', async () => {
    await mountRecording()
    const failed = snapshot('failed')
    failed.capture.failure = { code: 'text_insertion_failed', message: 'O campo mudou. Cole manualmente.', retryable: false }
    failed.capture.result = { finalText: 'Texto ditado', rawTranscript: 'Texto ditado', durationMs: 9000, language: 'pt', audioAvailable: false }
    emit('dictation://state', failed)
    expect(screen.getByRole('alert')).toHaveTextContent('O campo mudou')
    expect(screen.queryByRole('progressbar')).not.toBeInTheDocument()
    fireEvent.click(screen.getByRole('button', { name: 'Copiar texto' }))
    await waitFor(() => expect(native.invoke).toHaveBeenCalledWith('capture_copy', { finalText: 'Texto ditado' }))
    expect(native.invoke.mock.calls.some(([name]) => name === 'focus_main_window')).toBe(false)
  })

  it('can close microphone failure without opening the main application', async () => {
    await mountRecording()
    const failed = snapshot('failed')
    failed.capture.failure = { code: 'microphone_permission_denied', message: 'Permita o acesso ao microfone.', retryable: false }
    emit('dictation://state', failed)
    fireEvent.click(screen.getByRole('button', { name: 'Fechar' }))
    await waitFor(() => expect(native.invoke).toHaveBeenCalledWith('dictation_cancel'))
    expect(screen.queryByRole('button', { name: 'Copiar texto' })).not.toBeInTheDocument()
  })
})
