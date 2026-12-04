import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'
import { DictationOverlay } from './features/capture/DictationOverlay'
import { applyTheme } from './lib/theme'
import './styles/tokens.css'
import './styles/app.css'

// Provisional paint. The persisted preference only arrives with the first
// snapshot from Rust, and the CSP forbids the inline script that would
// otherwise resolve it before first paint, so the window opens on the system
// theme and App corrects it as soon as settings load. Starting on `system`
// rather than on light means the common case — Windows dark, app dark — never
// flashes at all.
applyTheme('system')
const dictationWindow = new URLSearchParams(window.location.search).has('dictation')
document.documentElement.classList.toggle('dictation-document', dictationWindow)

const container = document.getElementById('root')
if (!container) {
  throw new Error('Elemento #root ausente em index.html.')
}

createRoot(container).render(
  <StrictMode>
    {dictationWindow ? <DictationOverlay /> : <App />}
  </StrictMode>,
)
