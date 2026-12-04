import { act, render, screen, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { FileDropHint } from './FileDropHint'

const native = vi.hoisted(() => ({
  handlers: new Map<string, (event: { payload: unknown }) => void>(),
  unlisten: vi.fn(),
}))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    native.handlers.set(name, handler)
    return native.unlisten
  }),
}))

function emit(name: string, payload: unknown = { paths: ['C:\\audios\\reuniao.mp3'] }) {
  act(() => native.handlers.get(name)?.({ payload }))
}

async function mount(busy = false) {
  const view = render(<FileDropHint busy={busy} />)
  await waitFor(() => expect(native.handlers.has('tauri://drag-drop')).toBe(true))
  return view
}

beforeEach(() => {
  vi.clearAllMocks()
  native.handlers.clear()
})

describe('file drop hint', () => {
  it('stays out of the way until a file is dragged over the window', async () => {
    await mount()
    expect(screen.queryByTestId('file-drop-hint')).not.toBeInTheDocument()

    emit('tauri://drag-enter')

    expect(screen.getByRole('status')).toHaveTextContent('Solte para transcrever')
    expect(screen.getByRole('status')).toHaveTextContent('até 30 min')
  })

  it('disappears on drop, because Rust has taken the file from there', async () => {
    await mount()
    emit('tauri://drag-enter')
    emit('tauri://drag-drop')

    expect(screen.queryByTestId('file-drop-hint')).not.toBeInTheDocument()
  })

  it('disappears when the drag leaves the window', async () => {
    await mount()
    emit('tauri://drag-enter')
    emit('tauri://drag-leave', null)

    expect(screen.queryByTestId('file-drop-hint')).not.toBeInTheDocument()
  })

  it('says a flow is open instead of promising a transcription that will be refused', async () => {
    await mount(true)
    emit('tauri://drag-enter')

    expect(screen.getByRole('status')).toHaveTextContent('Um fluxo já está aberto')
    expect(screen.getByRole('status')).not.toHaveTextContent('Solte para transcrever')
  })

  it('releases all three native listeners on unmount', async () => {
    const view = await mount()
    view.unmount()

    await waitFor(() => expect(native.unlisten).toHaveBeenCalledTimes(3))
  })
})
