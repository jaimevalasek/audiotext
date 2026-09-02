import { useCallback, useEffect, useRef, useState } from 'react'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { BridgeError, bridge, onQuickFlowChange } from '../../lib/bridge'
import type { ExplainSnapshot, QuickFlowSnapshot } from '../../lib/types'

export type ExplainIntent = 'send' | 'regenerate' | 'copy' | 'save'

interface UseExplainOptions {
  initial: ExplainSnapshot
  onNotice: (message: string, tone: 'success' | 'error' | 'neutral') => void
  /** Called after Save persisted, so the shell can open the detail. */
  onIdeaSaved: (ideaId: string) => void
}

export interface ExplainController {
  snapshot: ExplainSnapshot
  /** Local: whether Send should also turn on trusted mode. */
  remember: boolean
  setRemember: (value: boolean) => void
  /** Non-null while an intent is in flight; disables the actions. */
  pending: ExplainIntent | null
  open: () => Promise<void>
  confirm: () => Promise<void>
  regenerate: () => Promise<void>
  cancel: () => Promise<void>
  copy: () => Promise<void>
  save: () => Promise<void>
}

/**
 * View state for the explain flow.
 *
 * Almost nothing is local: the stage, the snapshot preview, the destination and
 * the result are all projections pushed from Rust, because they describe things
 * only Rust knows — what the clipboard held, what was actually transmitted, what
 * the provider answered. The two local pieces are the trusted-mode checkbox
 * before it is submitted and the idempotency key for Save.
 */
export function useExplain({
  initial,
  onNotice,
  onIdeaSaved,
}: UseExplainOptions): ExplainController {
  const [snapshot, setSnapshot] = useState<ExplainSnapshot>(initial)
  const [remember, setRemember] = useState(false)
  const [pending, setPending] = useState<ExplainIntent | null>(null)

  // One id per generated result. A repeated Save during persistence reuses it,
  // so Rust collapses the clicks into a single idea (AC-AAT-experience-07).
  const operationId = useRef<string | null>(null)
  const lastStage = useRef(initial.stage)

  useEffect(() => {
    let disposed = false
    const unlisteners: UnlistenFn[] = []

    const attach = async () => {
      const unlisten = await onQuickFlowChange((next: QuickFlowSnapshot) => {
        setSnapshot(next.explain)
      })
      if (disposed) {
        unlisten()
        return
      }
      unlisteners.push(unlisten)
    }

    void attach()
    return () => {
      disposed = true
      for (const unlisten of unlisteners) unlisten()
    }
  }, [])

  useEffect(() => {
    const stage = snapshot.stage
    const entered = lastStage.current !== stage
    lastStage.current = stage

    // A fresh id on entering the stage — a regenerated answer is a different
    // idea — and also whenever a result is on screen without one. The second
    // condition is not defensive padding: the controller can be constructed
    // with a result already in the snapshot, and without it Save would be
    // permanently dead in exactly that case.
    if (stage === 'result' && (entered || operationId.current === null)) {
      operationId.current = crypto.randomUUID()
    }
    if (entered && stage === 'idle') {
      operationId.current = null
      setRemember(false)
      setPending(null)
    }
  }, [snapshot])

  const run = useCallback(
    async (
      intent: ExplainIntent,
      action: () => Promise<unknown>,
      failureFallback: string,
    ) => {
      if (pending) return
      setPending(intent)
      try {
        await action()
      } catch (error) {
        const message = error instanceof BridgeError ? error.message : failureFallback
        onNotice(message, 'error')
      } finally {
        setPending(null)
      }
    },
    [onNotice, pending],
  )

  const open = useCallback(async () => {
    try {
      setSnapshot((await bridge.requestExplain()).explain)
    } catch (error) {
      // A refused gesture is the normal way an unconfigured destination or an
      // empty clipboard surfaces. It is a sentence, not a broken overlay.
      const message =
        error instanceof BridgeError
          ? error.message
          : 'Não foi possível abrir a explicação do clipboard.'
      onNotice(message, 'error')
    }
  }, [onNotice])

  const confirm = useCallback(async () => {
    await run(
      'send',
      async () => {
        setSnapshot((await bridge.confirmExplain(remember)).explain)
      },
      'Não foi possível enviar o texto.',
    )
  }, [remember, run])

  const regenerate = useCallback(async () => {
    await run(
      'regenerate',
      async () => {
        setSnapshot((await bridge.regenerateExplain()).explain)
      },
      'Não foi possível pedir uma nova explicação.',
    )
  }, [run])

  const cancel = useCallback(async () => {
    try {
      setSnapshot((await bridge.cancelExplain()).explain)
    } catch (error) {
      const message =
        error instanceof BridgeError ? error.message : 'Não foi possível cancelar.'
      onNotice(message, 'error')
    }
  }, [onNotice])

  const copy = useCallback(async () => {
    await run(
      'copy',
      async () => {
        await bridge.copyExplanation()
        onNotice('Explicação copiada', 'success')
      },
      'Não foi possível copiar a explicação.',
    )
  }, [onNotice, run])

  const save = useCallback(async () => {
    const id = operationId.current
    if (!id) {
      onNotice('Nenhuma explicação aberta para salvar.', 'error')
      return
    }
    await run(
      'save',
      async () => {
        const outcome = await bridge.saveExplanation(id)
        onNotice('Explicação salva com a fonte', 'success')
        onIdeaSaved(outcome.ideaId)
      },
      'Não foi possível salvar a explicação.',
    )
  }, [onIdeaSaved, onNotice, run])

  return {
    snapshot,
    remember,
    setRemember,
    pending,
    open,
    confirm,
    regenerate,
    cancel,
    copy,
    save,
  }
}
