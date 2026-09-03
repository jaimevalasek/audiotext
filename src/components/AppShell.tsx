import { useEffect, useState, type ReactNode } from 'react'
import { windowChrome } from '../lib/bridge'
import type { HotkeyRegistration, ProviderStatus } from '../lib/types'

export type ShellRoute = 'library' | 'archive' | 'trash' | 'collections' | 'settings'

interface NavItem {
  route: ShellRoute
  icon: string
  label: string
  count?: number | undefined
}

interface AppShellProps {
  route: ShellRoute
  onNavigate: (route: ShellRoute) => void
  onOpenCapture: () => void
  onOpenExplain: () => void
  captureHotkey: string
  explainHotkey: string
  hotkeys: HotkeyRegistration[]
  providers: ProviderStatus[]
  libraryCount: number
  quickFlowBusy: boolean
  children: ReactNode
}

const READINESS_DOT: Record<ProviderStatus['readiness'], string> = {
  ready: 'status-dot',
  degraded: 'status-dot warn',
  not_ready: 'status-dot error',
}

const READINESS_LABEL: Record<ProviderStatus['readiness'], string> = {
  ready: 'pronto',
  degraded: 'degradado',
  not_ready: 'indisponível',
}

/**
 * Persistent chrome: titlebar with the two quick-flow gestures, navigation rail
 * and workspace slot.
 *
 * The keycaps show the accelerators the app actually registered, which is the
 * approved deviation from the prototype's fixed `Alt+1`/`Alt+2` badges. When a
 * hotkey fails to register the badge says so, because the tray and these
 * buttons must remain a working path to the same flow (AC-AAT-standalone-03).
 */
export function AppShell({
  route,
  onNavigate,
  onOpenCapture,
  onOpenExplain,
  captureHotkey,
  explainHotkey,
  hotkeys,
  providers,
  libraryCount,
  quickFlowBusy,
  children,
}: AppShellProps) {
  const navItems: NavItem[] = [
    { route: 'library', icon: '▤', label: 'Biblioteca', count: libraryCount },
    { route: 'archive', icon: '□', label: 'Arquivadas' },
    { route: 'trash', icon: '×', label: 'Lixeira' },
    { route: 'collections', icon: '#', label: 'Coleções' },
    { route: 'settings', icon: '⚙', label: 'Configurações' },
  ]

  const registrationFor = (accelerator: string) =>
    hotkeys.find((hotkey) => hotkey.accelerator === accelerator)

  const captureRegistration = registrationFor(captureHotkey)
  const explainRegistration = registrationFor(explainHotkey)

  return (
    <div className="app-shell">
      {/* The window draws no native frame any more, so this header is the
          titlebar. `data-tauri-drag-region` sits on the header alone: the empty
          span between the brand and the quick actions is the grip, and the
          controls layered over it stay clickable. Double-clicking the grip
          maximises, which Tauri handles from the same attribute. */}
      <header className="titlebar" data-tauri-drag-region>
        <button
          type="button"
          className="brand button ghost"
          onClick={() => onNavigate('library')}
          aria-label="Abrir Biblioteca"
        >
          <span className="brand-mark" aria-hidden="true" />
          <span className="brand-copy">
            <strong>AudioText</strong>
            <small>memória falada</small>
          </span>
        </button>

        <div className="quick-actions">
          <button
            type="button"
            className="button record"
            onClick={onOpenCapture}
            data-testid="open-capture"
          >
            <span aria-hidden="true">●</span> Capturar ideia
            <HotkeyBadge accelerator={captureHotkey} registration={captureRegistration} />
          </button>
          <button
            type="button"
            className="button primary"
            onClick={onOpenExplain}
            data-testid="open-explain"
          >
            <span aria-hidden="true">≋</span> Explicar clipboard
            <HotkeyBadge accelerator={explainHotkey} registration={explainRegistration} />
          </button>
        </div>

        <WindowControls />
      </header>

      <aside className="rail">
        <div className="rail-label">Memória</div>
        <nav className="rail-nav" aria-label="Navegação principal">
          {navItems.map((item) => (
            <button
              key={item.route}
              type="button"
              className={item.route === route ? 'nav-link active' : 'nav-link'}
              onClick={() => onNavigate(item.route)}
              aria-current={item.route === route ? 'page' : undefined}
              data-testid={`nav-${item.route}`}
            >
              <span className="nav-icon" aria-hidden="true">
                {item.icon}
              </span>
              <span className="nav-text">{item.label}</span>
              {item.count === undefined ? null : (
                <span className="nav-count">{item.count}</span>
              )}
            </button>
          ))}
        </nav>

        <div className="rail-spacer" />

        <div className="provider-mini">
          {providers.map((provider) => (
            <div className="provider-line" key={provider.id}>
              <span>{provider.label}</span>
              <span
                className={READINESS_DOT[provider.readiness]}
                role="img"
                aria-label={`${provider.label}: ${READINESS_LABEL[provider.readiness]}. ${provider.detail}`}
                title={provider.detail}
              />
            </div>
          ))}
        </div>
      </aside>

      <main className="workspace" aria-busy={quickFlowBusy}>
        {children}
      </main>
    </div>
  )
}

/**
 * Minimise, maximise/restore and close, standing in for the frame Windows no
 * longer draws.
 *
 * Maximised is frame state rather than application state, so it lives here and
 * not in `App`, and it is read back from the window instead of inferred from
 * the click — Win+Up, a drag to the top edge and the snap gestures all maximise
 * without touching these buttons.
 */
function WindowControls() {
  const [maximized, setMaximized] = useState(false)

  useEffect(() => {
    let alive = true

    const sync = () => {
      windowChrome
        .isMaximized()
        .then((value) => {
          if (alive) setMaximized(value)
        })
        .catch(() => {})
    }

    sync()
    const unlisten = windowChrome.onResized(sync).catch(() => () => {})

    return () => {
      alive = false
      unlisten.then((stop) => stop()).catch(() => {})
    }
  }, [])

  return (
    <div className="window-controls">
      <button
        type="button"
        className="window-button"
        onClick={() => void windowChrome.minimize()}
        aria-label="Minimizar"
        data-testid="window-minimize"
      >
        <WindowGlyph paths={['M0 5.5h10']} />
      </button>
      <button
        type="button"
        className="window-button"
        onClick={() => void windowChrome.toggleMaximize()}
        aria-label={maximized ? 'Restaurar' : 'Maximizar'}
        data-testid="window-maximize"
      >
        {maximized ? (
          <WindowGlyph paths={['M2.5 2.5v-2h7v7h-2', 'M0.5 2.5h7v7h-7z']} />
        ) : (
          <WindowGlyph paths={['M0.5 0.5h9v9h-9z']} />
        )}
      </button>
      <button
        type="button"
        className="window-button close"
        onClick={() => void windowChrome.close()}
        aria-label="Fechar"
        data-testid="window-close"
      >
        <WindowGlyph paths={['M0.5 0.5l9 9', 'M9.5 0.5l-9 9']} />
      </button>
    </div>
  )
}

/**
 * Drawn rather than typed. The rest of the shell uses text glyphs, but a
 * restore icon has no character that is safe to assume is installed, and a
 * window control that renders as a missing-glyph box is worse than an
 * inconsistency. `currentColor` keeps them on the theme.
 */
function WindowGlyph({ paths }: { paths: string[] }) {
  return (
    <svg viewBox="0 0 10 10" aria-hidden="true" focusable="false">
      {paths.map((path) => (
        <path key={path} d={path} fill="none" stroke="currentColor" />
      ))}
    </svg>
  )
}

function HotkeyBadge({
  accelerator,
  registration,
}: {
  accelerator: string
  registration: HotkeyRegistration | undefined
}) {
  if (registration && !registration.registered) {
    return (
      <span className="keycap" title={registration.conflictReason ?? 'Atalho indisponível'}>
        atalho em conflito
      </span>
    )
  }
  return <span className="keycap">{accelerator}</span>
}
