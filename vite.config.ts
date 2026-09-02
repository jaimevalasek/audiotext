import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

/**
 * The desktop app is the product. This dev server exists so `tauri dev` has
 * something to load, and so the AIOSON Play IDE can embed the web layer as a
 * convenience preview. Honouring process.env.PORT is what makes that preview
 * work; it is not a Play app contract and nothing in the app depends on it.
 */
const DEFAULT_PORT = 5183
const port = Number(process.env.PORT ?? DEFAULT_PORT)

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port,
    // Tauri points at a fixed devUrl; silently moving to another port would
    // leave the desktop window on a blank page.
    strictPort: true,
    host: '127.0.0.1',
    watch: {
      ignored: ['**/src-tauri/**', '**/artifacts/**'],
    },
  },
  build: {
    outDir: 'dist',
    // Windows 11 only in V1: the WebView2 runtime tracks Edge, so there is no
    // reason to down-level past what it supports.
    target: 'chrome110',
    sourcemap: true,
    emptyOutDir: true,
  },
})
