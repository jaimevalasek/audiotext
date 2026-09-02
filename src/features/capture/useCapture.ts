import { useCallback, useEffect, useRef, useState } from 'react'
import type { UnlistenFn } from '@tauri-apps/api/event'
import {
  BridgeError,
  bridge,
  onCaptureLevel,
  onQuickFlowChange,
} from '../../lib/bridge'
import type { QuickFlowSnapshot } from '../../lib/types'

export type CaptureIntent = 'copy' | 'insert' | 'save' | 'copy-save'

interface UseCaptureOptions {
  initial: QuickFlowSnapshot
  /** Raised for every user-visible outcome, success or failure. */
  onNotice: (message: string, tone: 'success' | 'error' | 'neutral') => void
  /** Called after Save/Copy & Save persisted, so the shell can open the detail. */
  onIdeaSaved: (ideaId: string) => void
}

export interface CaptureController {
  snapshot: QuickFlowSnapshot
  level: number
  elapsedMs: number
  finalText: string
  keepAudio: boolean
  /** Non-null while a persistence intent is in flight; disables the actions. */
  pendingIntent: CaptureIntent | null
  confirmingDiscard: boolean
  /** True while the pinned sidecar/model download is running. */
  installingModels: boolean
  setFinalText: (value: string) => void
  setKeepAudio: (value: boolean) => void
  start: () => Promise<void>
  stop: () => Promise<void>
  requestCancel: () => void
  dismissCancel: () => void
  confirmDiscard: () => Promise<void>
  retryTranscription: () => Promise<void>
  recordAgain: () => Promise<void>
  /** Downloads the pinned sidecar and model after the user consents. */
  installModels: () => Promise<void>
  copy: () => Promise<void>
  insert: () => Promise<void>
  save: (options: { copyToClipboard: boolean }) => Promise<void>
}

/**
 * Owns the capture flow's view state and its subscription to the Rust
 * coordinator.
 *
 * Two things are deliberately local: the edited final text (the raw transcript
 * stays untouched in the snapshot) and the operation id used for idempotent
 * persistence. Everything else is a projection pushed from Rust.
 */
export function useCapture({
  initial,
  onNotice,
  onIdeaSaved,
}: UseCaptureOptions): CaptureController {
  const [snapshot, setSnapshot] = useState<QuickFlowSnapshot>(initial)
  const [level, setLevel] = useState(0)
  const [elapsedMs, setElapsedMs] = useState(initial.capture.elapsedMs)
  const [finalText, setFinalText] = useState('')
  const [keepAudio, setKeepAudio] = useState(false)
  const [pendingIntent, setPendingIntent] = useState<CaptureIntent | null>(null)
  const [confirmingDiscard, setConfirmingDiscard] = useState(false)
  const [installingModels, setInstallingModels] = useState(false)

  // One id per result card. Repeated Save/Copy & Save clicks reuse it, so Rust
  // collapses them into a single idea and a single clipboard write.
  const operationId = useRef<string | null>(null)
  const lastStage = useRef(initial.capture.stage)

  useEffect(() => {
    let disposed = false
    const unlisteners: UnlistenFn[] = []

    const attach = async () => {
      const [flow, levels] = await Promise.all([
        onQuickFlowChange((next) => {
          setSnapshot(next)
          setElapsedMs(next.capture.elapsedMs)
          if (next.capture.stage !== 'recording') {
            setLevel(0)
          }
        }),
        onCaptureLevel((event) => {
          setLevel(event.level)
          setElapsedMs(event.elapsedMs)
        }),
      ])
      if (disposed) {
        flow()
        levels()
        return
      }
      unlisteners.push(flow, levels)
    }

    void attach()

    return () => {
      disposed = true
      for (const unlisten of unlisteners) unlisten()
    }
  }, [])

  // Seed the editable text exactly once per transcription, so typing is never
  // overwritten by a later coordinator broadcast.
  useEffect(() => {
    const stage = snapshot.capture.stage
    const entered = lastStage.current !== stage
    lastStage.current = stage

    if (entered && stage === 'result' && snapshot.capture.result) {
      setFinalText(snapshot.capture.result.finalText)
      setKeepAudio(false)
      operationId.current = crypto.randomUUID()
    }
    if (entered && stage === 'idle') {
      setFinalText('')
      setKeepAudio(false)
      operationId.current = null
      setPendingIntent(null)
      setConfirmingDiscard(false)
    }
  }, [snapshot])

  const run = useCallback(
    async (action: () => Promise<QuickFlowSnapshot>, failureFallback: string) => {
      try {
        setSnapshot(await action())
      } catch (error) {
        const message = error instanceof BridgeError ? error.message : failureFallback
        onNotice(message, 'error')
      }
    },
    [onNotice],
  )

  const start = useCallback(async () => {
    await run(bridge.startCapture, 'Não foi possível iniciar a gravação.')
  }, [run])

  const stop = useCallback(async () => {
    await run(bridge.stopCapture, 'Não foi possível encerrar a gravação.')
  }, [run])

  const requestCancel = useCallback(() => setConfirmingDiscard(true), [])
  const dismissCancel = useCallback(() => setConfirmingDiscard(false), [])

  const confirmDiscard = useCallback(async () => {
    setConfirmingDiscard(false)
    const recording = snapshot.capture.stage === 'recording'
    await run(
      recording ? bridge.cancelCapture : bridge.discardCapture,
      'Não foi possível descartar a gravação.',
    )
    onNotice('Gravação descartada', 'neutral')
  }, [onNotice, run, snapshot.capture.stage])

  const retryTranscription = useCallback(async () => {
    await run(bridge.retryTranscription, 'Não foi possível tentar novamente.')
  }, [run])

  const recordAgain = useCallback(async () => {
    await run(bridge.discardCapture, 'Não foi possível descartar a gravação.')
    await run(bridge.startCapture, 'Não foi possível iniciar a gravação.')
  }, [run])

  const installModels = useCallback(async () => {
    if (installingModels) return
    setInstallingModels(true)
    onNotice('Baixando o transcritor local. Isso acontece uma única vez.', 'neutral')
    try {
      // The consent flag is explicit: the user pressed a button that named the
      // download. Rust refuses the call without it.
      await bridge.installModels(true)
      onNotice('Transcritor local instalado e verificado', 'success')
    } catch (error) {
      const message =
        error instanceof BridgeError
          ? error.message
          : 'Não foi possível instalar o transcritor local.'
      onNotice(message, 'error')
    } finally {
      setInstallingModels(false)
    }
  }, [installingModels, onNotice])

  const copy = useCallback(async () => {
    if (pendingIntent) return
    setPendingIntent('copy')
    try {
      await bridge.copyCapture(finalText)
      onNotice('Transcrição copiada', 'success')
    } catch (error) {
      const message =
        error instanceof BridgeError ? error.message : 'Não foi possível copiar o texto.'
      onNotice(message, 'error')
    } finally {
      setPendingIntent(null)
    }
  }, [finalText, onNotice, pendingIntent])

  const insert = useCallback(async () => {
    if (pendingIntent || !snapshot.capture.canInsert) return
    setPendingIntent('insert')
    try {
      await bridge.insertCapture(finalText)
      onNotice('Texto inserido no campo anterior', 'success')
    } catch (error) {
      const message =
        error instanceof BridgeError
          ? error.message
          : 'Não foi possível inserir. O texto continua copiado para você colar manualmente.'
      onNotice(message, 'error')
    } finally {
      setPendingIntent(null)
    }
  }, [finalText, onNotice, pendingIntent, snapshot.capture.canInsert])

  const save = useCallback(
    async ({ copyToClipboard }: { copyToClipboard: boolean }) => {
      if (pendingIntent) return
      const id = operationId.current
      if (!id) {
        onNotice('Nenhuma transcrição aberta para salvar.', 'error')
        return
      }

      setPendingIntent(copyToClipboard ? 'copy-save' : 'save')
      try {
        const outcome = await bridge.saveCapture({
          finalText,
          keepAudio,
          copyToClipboard,
          operationId: id,
        })
        onNotice(
          outcome.clipboardUpdated ? 'Ideia salva e copiada' : 'Ideia salva',
          'success',
        )
        onIdeaSaved(outcome.ideaId)
      } catch (error) {
        const message =
          error instanceof BridgeError ? error.message : 'Não foi possível salvar a ideia.'
        onNotice(message, 'error')
      } finally {
        setPendingIntent(null)
      }
    },
    [finalText, keepAudio, onIdeaSaved, onNotice, pendingIntent],
  )

  return {
    snapshot,
    level,
    elapsedMs,
    finalText,
    keepAudio,
    pendingIntent,
    confirmingDiscard,
    installingModels,
    setFinalText,
    setKeepAudio,
    start,
    stop,
    requestCancel,
    dismissCancel,
    confirmDiscard,
    retryTranscription,
    recordAgain,
    installModels,
    copy,
    insert,
    save,
  }
}
