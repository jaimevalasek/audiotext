import { useState } from 'react'
import type { SpeechPlan } from '../../lib/types'

/**
 * Listening to an explanation (CAP-AAT-speak).
 *
 * What is here and what is deliberately not:
 *
 * The pt-BR voice is a gate, not a default (PROM-011, AC-AAT-speak-03). Until
 * the owner's listening test passes, no approved engine is installed, and this
 * component renders that state — the reason, and the fact that Copy and Save are
 * untouched (AC-AAT-speak-04).
 *
 * There is no Play/Pause/Stop drawn here yet, and that is the point. Controls
 * that cannot produce audio are a promise the app does not keep; the honest
 * surface is the one that says why. When an approved voice exists, this
 * component gains the transport alongside the per-segment audio the boundary
 * will then be able to deliver.
 */

export interface AudioPlayerProps {
  /**
   * Asks Rust to prepare the speech. Rejects with the boundary's own sentence
   * when there is no approved voice.
   */
  onPrepare: () => Promise<SpeechPlan>
}

type State =
  | { kind: 'idle' }
  | { kind: 'preparing' }
  | { kind: 'unavailable'; reason: string }
  | { kind: 'ready'; plan: SpeechPlan }

export function AudioPlayer({ onPrepare }: AudioPlayerProps) {
  const [state, setState] = useState<State>({ kind: 'idle' })

  const prepare = () => {
    setState({ kind: 'preparing' })
    void (async () => {
      try {
        setState({ kind: 'ready', plan: await onPrepare() })
      } catch (error) {
        setState({
          kind: 'unavailable',
          reason:
            error instanceof Error
              ? error.message
              : 'Não há voz pt-BR disponível nesta máquina.',
        })
      }
    })()
  }

  return (
    <div className="audio-block" data-testid="speak-block">
      <button
        type="button"
        className="button"
        onClick={prepare}
        disabled={state.kind === 'preparing'}
        data-testid="speak-prepare"
      >
        {state.kind === 'preparing' ? 'Preparando…' : 'Ouvir explicação'}
      </button>

      {state.kind === 'unavailable' ? (
        <p className="hint" role="status" data-testid="speak-unavailable">
          {state.reason}
        </p>
      ) : null}

      {state.kind === 'ready' ? (
        <p className="hint" role="status" data-testid="speak-ready">
          Voz: {state.plan.voice}. Texto preparado em {state.plan.segments.length}{' '}
          {state.plan.segments.length === 1 ? 'trecho' : 'trechos'}, na ordem em que
          serão falados.
        </p>
      ) : null}
    </div>
  )
}
