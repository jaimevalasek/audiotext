import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  applyTheme,
  isThemePreference,
  resolveTheme,
  systemTheme,
  watchSystemTheme,
} from './theme'

/**
 * `matchMedia` is not implemented by jsdom, so every test that reaches the OS
 * preference has to install one. The stub records its listeners, which is how
 * the unsubscribe assertion below can be real rather than assumed.
 */
function stubMatchMedia(matches: boolean) {
  const listeners = new Set<(event: MediaQueryListEvent) => void>()
  const query = {
    matches,
    media: '(prefers-color-scheme: dark)',
    addEventListener: (_: string, listener: (event: MediaQueryListEvent) => void) => {
      listeners.add(listener)
    },
    removeEventListener: (_: string, listener: (event: MediaQueryListEvent) => void) => {
      listeners.delete(listener)
    },
  }
  vi.stubGlobal(
    'matchMedia',
    vi.fn(() => query),
  )
  return {
    listeners,
    emit(dark: boolean) {
      for (const listener of listeners) listener({ matches: dark } as MediaQueryListEvent)
    },
  }
}

afterEach(() => {
  vi.unstubAllGlobals()
  delete document.documentElement.dataset['theme']
})

describe('theme preference', () => {
  it('accepts only the three shapes Rust can persist', () => {
    expect(isThemePreference('light')).toBe(true)
    expect(isThemePreference('dark')).toBe(true)
    expect(isThemePreference('system')).toBe(true)
    expect(isThemePreference('sepia')).toBe(false)
    expect(isThemePreference(null)).toBe(false)
  })

  it('resolves a pinned preference without consulting the OS', () => {
    stubMatchMedia(true)
    expect(resolveTheme('light')).toBe('light')
    expect(resolveTheme('dark')).toBe('dark')
  })

  it('resolves system from the OS preference', () => {
    stubMatchMedia(true)
    expect(systemTheme()).toBe('dark')
    expect(resolveTheme('system')).toBe('dark')
  })

  it('falls back to light where matchMedia is unavailable', () => {
    vi.stubGlobal('matchMedia', undefined)
    expect(systemTheme()).toBe('light')
    expect(resolveTheme('system')).toBe('light')
  })
})

describe('applyTheme', () => {
  it('writes the resolved theme onto the root element', () => {
    stubMatchMedia(false)
    expect(applyTheme('dark')).toBe('dark')
    expect(document.documentElement.dataset['theme']).toBe('dark')

    expect(applyTheme('light')).toBe('light')
    expect(document.documentElement.dataset['theme']).toBe('light')
  })

  it('turns system into the concrete theme the OS asks for', () => {
    stubMatchMedia(true)
    expect(applyTheme('system')).toBe('dark')
    expect(document.documentElement.dataset['theme']).toBe('dark')
  })
})

describe('watchSystemTheme', () => {
  it('reports a Windows theme change while the app is open', () => {
    const media = stubMatchMedia(false)
    const seen: string[] = []
    const stop = watchSystemTheme((theme) => seen.push(theme))

    media.emit(true)
    media.emit(false)
    expect(seen).toEqual(['dark', 'light'])

    stop()
    media.emit(true)
    expect(seen).toEqual(['dark', 'light'])
  })

  it('is a no-op where matchMedia is unavailable', () => {
    vi.stubGlobal('matchMedia', undefined)
    expect(() => watchSystemTheme(() => {})()).not.toThrow()
  })
})
