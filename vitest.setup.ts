import '@testing-library/jest-dom/vitest'
import { afterEach, vi } from 'vitest'
import { cleanup } from '@testing-library/react'

afterEach(() => {
  cleanup()
})

// jsdom has no matchMedia. The app reads prefers-reduced-motion and
// prefers-color-scheme, so the stub answers "no preference" unless a test
// overrides it with vi.stubGlobal.
//
// Deliberately a plain function rather than a vi.fn: `restoreMocks` in
// vitest.config.ts strips a mock's implementation after every test, which would
// leave matchMedia returning undefined from the second test onwards.
if (!window.matchMedia) {
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
  })) as unknown as typeof window.matchMedia
}

// scrollIntoView is used for focus management and is absent in jsdom.
if (!Element.prototype.scrollIntoView) {
  Element.prototype.scrollIntoView = vi.fn()
}

// jsdom has no object URLs. The kept-audio player turns the bytes Rust returns
// into one, so the stub hands back a recognisable handle and records the
// release — a test can then prove the page is not accumulating recordings.
//
// Plain functions, not vi.fn, for the same reason matchMedia is: `restoreMocks`
// would strip the implementation after the first test.
if (!URL.createObjectURL) {
  let handles = 0
  URL.createObjectURL = () => `blob:audiotext/${(handles += 1)}`
  URL.revokeObjectURL = () => {}
}
