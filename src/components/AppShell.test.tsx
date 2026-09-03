import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { AppShell } from './AppShell'

vi.mock('../lib/bridge', () => ({
  windowChrome: {
    minimize: vi.fn(async () => {}),
    toggleMaximize: vi.fn(async () => {}),
    close: vi.fn(async () => {}),
    isMaximized: vi.fn(async () => false),
    onResized: vi.fn(async () => () => {}),
  },
}))

const { windowChrome } = await import('../lib/bridge')

/**
 * The shell's own frame.
 *
 * The window runs undecorated, so these three buttons and the drag region are
 * the only way to move, resize by gesture or dismiss it. What the suite pins is
 * that they exist, that they are named for a screen reader — an icon-only
 * control has no other name — and that closing goes through the window's close
 * event rather than a second definition of what closing means.
 */
function shell() {
  return render(
    <AppShell
      route="library"
      onNavigate={vi.fn()}
      onOpenCapture={vi.fn()}
      onOpenExplain={vi.fn()}
      captureHotkey="Ctrl+Alt+G"
      explainHotkey="Ctrl+Alt+E"
      hotkeys={[]}
      providers={[]}
      libraryCount={0}
      quickFlowBusy={false}
    >
      <p>conteúdo</p>
    </AppShell>,
  )
}

beforeEach(() => {
  vi.mocked(windowChrome.isMaximized).mockResolvedValue(false)
})

describe('AppShell window chrome', () => {
  it('gives the header a drag region, since no native frame does', () => {
    const { container } = shell()
    expect(container.querySelector('.titlebar')).toHaveAttribute('data-tauri-drag-region')
  })

  it('names every icon-only frame control', async () => {
    shell()
    await waitFor(() => expect(windowChrome.isMaximized).toHaveBeenCalled())

    expect(screen.getByRole('button', { name: 'Minimizar' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Maximizar' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Fechar' })).toBeInTheDocument()
  })

  it('drives the window from the buttons', async () => {
    const user = userEvent.setup()
    shell()

    await user.click(screen.getByTestId('window-minimize'))
    expect(windowChrome.minimize).toHaveBeenCalledTimes(1)

    await user.click(screen.getByTestId('window-maximize'))
    expect(windowChrome.toggleMaximize).toHaveBeenCalledTimes(1)

    // Not `hide`: Rust intercepts CloseRequested and hides to the tray, so the
    // button must raise the same event the native one raised instead of
    // deciding for itself what closing means.
    await user.click(screen.getByTestId('window-close'))
    expect(windowChrome.close).toHaveBeenCalledTimes(1)
  })

  it('offers Restaurar once the window is already maximised', async () => {
    vi.mocked(windowChrome.isMaximized).mockResolvedValue(true)
    shell()

    await waitFor(() =>
      expect(screen.getByTestId('window-maximize')).toHaveAccessibleName('Restaurar'),
    )
  })
})
