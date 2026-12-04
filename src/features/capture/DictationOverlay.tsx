import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { CaptureLevelEvent, CaptureStage, QuickFlowSnapshot } from '../../lib/types'

const BAR_COUNT = 32
const EMPTY_LEVELS = Array<number>(BAR_COUNT).fill(0)

/** A projection of native capture; this window never claims keyboard focus. */
export function DictationOverlay() {
  const [stage, setStage] = useState<CaptureStage>('idle')
  const [levels, setLevels] = useState(EMPTY_LEVELS)
  const [elapsedMs, setElapsedMs] = useState(0)
  const [error, setError] = useState<string | null>(null)
  const [recoveryText, setRecoveryText] = useState<string | null>(null)
  const [pending, setPending] = useState(false)
  const stageRef = useRef<CaptureStage>('idle')

  useEffect(() => {
    let disposed = false
    let revision = 0
    const unlisteners: UnlistenFn[] = []
    const update = (snapshot: QuickFlowSnapshot) => {
      if (disposed) return
      const next = snapshot.capture.stage
      if (stageRef.current !== next) {
        setPending(false)
        setError(null)
        setLevels(EMPTY_LEVELS)
      }
      stageRef.current = next
      setError(snapshot.capture.failure?.message ?? null)
      setRecoveryText(snapshot.capture.result?.finalText ?? null)
      setStage(next)
      setElapsedMs(snapshot.capture.elapsedMs)
    }
    const attach = async () => {
      // Install listeners before declaring readiness, so the first sample and
      // recording transition cannot race the initial webview load.
      for (const subscription of [
        () => listen<QuickFlowSnapshot>('dictation://state', (event) => {
          revision += 1
          update(event.payload)
        }),
        () => listen<CaptureLevelEvent>('capture://level', (event) => {
          if (disposed || stageRef.current !== 'recording') return
          const level = Number.isFinite(event.payload.level)
            ? Math.max(0, Math.min(1, event.payload.level)) : 0
          setLevels((current) => [...current.slice(1), level])
          setElapsedMs(event.payload.elapsedMs)
        }),
      ]) {
        const unlisten = await subscription()
        if (disposed) { unlisten(); return }
        unlisteners.push(unlisten)
      }
      const before = revision
      const snapshot = await invoke<QuickFlowSnapshot>('dictation_ready')
      if (revision === before) update(snapshot)
    }
    void attach().catch(() => {
      if (!disposed) setError('O indicador não conseguiu se conectar. Reinicie o AudioText.')
    })
    return () => {
      disposed = true
      unlisteners.forEach((unlisten) => unlisten())
    }
  }, [])

  const act = async (command: 'capture_stop' | 'dictation_cancel' | 'capture_copy') => {
    if (pending) return
    setPending(true)
    try {
      if (command === 'capture_copy') {
        await invoke(command, { finalText: recoveryText })
      } else {
        await invoke(command)
      }
    } catch {
      setError('Não foi possível concluir a ação. Tente novamente.')
    } finally {
      setPending(false)
    }
  }

  const recording = stage === 'recording'
  const processing = stage === 'transcribing' || stage === 'result' || pending
  const seconds = Math.floor(elapsedMs / 1000)
  const clock = `${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`

  return (
    <main className="dictation-indicator" aria-label="Ditado AudioText">
      <style>{STYLES}</style>
      <div className="dictation-heading">
        <strong role="status">{error ? 'Ditado não concluído' : processing ? 'Processando áudio…' : recording ? 'Ouvindo você' : 'Preparando microfone…'}</strong>
        <span className="dictation-clock">{clock}</span>
      </div>
      {!error && (recording && !pending ? (
        <div className="dictation-wave" role="meter" aria-label="Nível do microfone"
          aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round((levels[BAR_COUNT - 1] ?? 0) * 100)}>
          {levels.map((level, index) => (
            <span key={index} data-testid="dictation-bar" style={{ height: `${3 + Math.sqrt(level) * 29}px` }} />
          ))}
        </div>
      ) : (
        <div className="dictation-progress" role="progressbar" aria-label={processing ? 'Transcrevendo e inserindo texto' : 'Abrindo microfone'}>
          <span />
        </div>
      ))}
      {error ? <>
        <p className="dictation-error" role="alert">{error}</p>
        <div className="dictation-actions">
          {recoveryText && <button type="button" disabled={pending} onClick={() => void act('capture_copy')}>Copiar texto</button>}
          <button type="button" disabled={pending} onClick={() => void act('dictation_cancel')}>Fechar</button>
        </div>
      </> : (
        <div className="dictation-footer">
          <span>{processing ? 'O texto será inserido no campo' : 'Ctrl+Alt+D para concluir'}</span>
          {recording && !pending && <div className="dictation-actions">
            <button type="button" aria-label="Cancelar ditado" onClick={() => void act('dictation_cancel')}>Cancelar</button>
            <button type="button" aria-label="Concluir ditado" onClick={() => void act('capture_stop')}>Concluir</button>
          </div>}
        </div>
      )}
    </main>
  )
}

// Scoped to this tiny native window; the main application keeps its own canvas.
const STYLES = `
html.dictation-document, .dictation-document body, .dictation-document #root {
  background: transparent; min-width: 0; min-height: 0; width: 100%; height: 100%;
  margin: 0; overflow: hidden;
}
.dictation-document #root { display: grid; place-items: center; padding: 12px; box-sizing: border-box; }
.dictation-indicator {
  width: 100%; box-sizing: border-box; padding: 16px; border: 1px solid var(--line-strong);
  border-radius: var(--radius-lg); background: var(--paper); color: var(--ink);
  box-shadow: var(--shadow-tight); font-size: 12px;
}
.dictation-heading { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.dictation-heading strong { font-size: 14px; font-weight: 600; }
.dictation-clock { color: var(--ink-soft); font-variant-numeric: tabular-nums; }
.dictation-wave { display: flex; align-items: center; gap: 4px; height: 36px; margin: 8px 0; }
.dictation-wave span { flex: 1; min-width: 0; border-radius: 4px; background: var(--voice); transition: height 150ms ease; }
.dictation-progress { height: 4px; margin: 24px 0; overflow: hidden; border-radius: 4px; background: var(--line); }
.dictation-progress span { display: block; width: 40%; height: 100%; background: var(--ink-soft); animation: dictation-process 1.4s ease-in-out infinite; }
.dictation-footer { display: flex; align-items: center; justify-content: space-between; gap: 8px; color: var(--ink-soft); min-height: 28px; }
.dictation-actions { display: flex; gap: 4px; }
.dictation-actions button { font: inherit; min-height: 28px; padding: 4px; border: 0; border-radius: var(--radius-sm); background: transparent; color: var(--ink); cursor: pointer; }
.dictation-actions button:hover { background: var(--line); }
.dictation-actions button:focus-visible { outline: 2px solid var(--ink); outline-offset: 2px; }
.dictation-error { color: var(--danger-ink); margin: 12px 0; max-height: 128px; overflow-y: auto; }
@keyframes dictation-process { from { transform: translateX(-100%); } to { transform: translateX(350%); } }
@media (prefers-reduced-motion: reduce) { .dictation-wave span { transition: none; } .dictation-progress span { animation: none; width: 100%; opacity: .6; } }
`
