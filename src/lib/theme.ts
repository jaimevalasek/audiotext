/**
 * Theme resolution.
 *
 * The preference itself lives in `settings.json` and is owned by Rust, like
 * every other setting. This module only does the part that is genuinely a
 * browser concern: turning `system` into a concrete theme by asking the OS, and
 * writing the result onto <html> where the token sheet can see it.
 *
 * Nothing is stored here. A second store for a view preference would be one
 * more thing that can disagree with what the app actually persisted.
 */

export type ThemePreference = 'light' | 'dark' | 'system'
export type ResolvedTheme = 'light' | 'dark'

export const THEME_PREFERENCES: readonly ThemePreference[] = ['light', 'dark', 'system']

const DARK_QUERY = '(prefers-color-scheme: dark)'

export function isThemePreference(value: unknown): value is ThemePreference {
  return typeof value === 'string' && (THEME_PREFERENCES as readonly string[]).includes(value)
}

/** What the OS currently asks for. Falls back to light where `matchMedia` is absent. */
export function systemTheme(): ResolvedTheme {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return 'light'
  return window.matchMedia(DARK_QUERY).matches ? 'dark' : 'light'
}

export function resolveTheme(preference: ThemePreference): ResolvedTheme {
  return preference === 'system' ? systemTheme() : preference
}

/**
 * Writes the resolved theme onto <html>. `data-theme` selects the token block
 * and `color-scheme` (set by that same block) makes scrollbars, native controls
 * and the selection highlight follow instead of staying stubbornly light.
 */
export function applyTheme(preference: ThemePreference): ResolvedTheme {
  const resolved = resolveTheme(preference)
  document.documentElement.dataset['theme'] = resolved
  return resolved
}

/**
 * Reacts to the user changing the Windows theme while the app is open. Only
 * meaningful under `system`; the caller unsubscribes when the preference is
 * pinned, so a pinned theme never moves under the user.
 */
export function watchSystemTheme(handler: (theme: ResolvedTheme) => void): () => void {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return () => {}
  const query = window.matchMedia(DARK_QUERY)
  const listener = (event: MediaQueryListEvent) => handler(event.matches ? 'dark' : 'light')
  query.addEventListener('change', listener)
  return () => query.removeEventListener('change', listener)
}
