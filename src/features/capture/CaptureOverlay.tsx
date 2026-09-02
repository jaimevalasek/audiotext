import { useEffect, useId, useRef } from 'react'
import type { CaptureController } from './useCapture'
import { LIMITS } from '../../lib/types'

const WAVEFORM_BARS = 36

function formatClock(milliseconds: number): string {
  const total = Math.max(0, Math.floor(milliseconds / 1000))
  const minutes = String(Math.floor(total / 60)).padStart(2, '0')
  const seconds = String(total % 60).padStart(2, '0')
  return `${minutes}:${seconds}`
}

interface CaptureOverlayProps {
  controller: CaptureController
}

/**
 * The capture quick flow: recording, transcribing, result and failure.
 *
 * Every stage is a dialog with its own heading and actions, and every stage
 * states in words what is happening to the audio — a recording indicator that
 * is only a colour would not satisfy AC-AAT-capture-01 or AC-AAT-experience-02.
 */
export function CaptureOverlay({ controller }: CaptureOverlayProps) {
  const { snapshot, confirmingDiscard } = controller
  const stage = snapshot.capture.stage
  const open = stage !== 'idle'
  const layerRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    // Escape asks to discard rather than closing silently: leaving a recording
    // running behind a dismissed overlay is exactly the "silent capture" the
    // product forbids.
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      if (confirmingDiscard) controller.dismissCancel()
      else controller.requestCancel()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [confirmingDiscard, controller, open])

  useEffect(() => {
    if (!open) return
    const focusable = layerRef.current?.querySelector<HTMLElement>(
      'button, textarea, input, [href], select, [tabindex]:not([tabindex="-1"])',
    )
    focusable?.focus()
  }, [open, stage])

  if (!open) return null

  return (
    <>
      <div className="overlay-layer open" ref={layerRef} data-testid="capture-overlay">
        {stage === 'recording' ? <RecordingStage controller={controller} /> : null}
        {stage === 'transcribing' ? <TranscribingStage controller={controller} /> : null}
        {stage === 'failed' ? <FailureStage controller={controller} /> : null}
        {stage === 'result' ? <ResultStage controller={controller} /> : null}
      </div>
      {confirmingDiscard ? <DiscardConfirm controller={controller} /> : null}
    </>
  )
}

function RecordingStage({ controller }: CaptureOverlayProps) {
  const { snapshot, level, elapsedMs } = controller
  const remainingSeconds = Math.max(
    0,
    Math.floor((snapshot.capture.maxSeconds * 1000 - elapsedMs) / 1000),
  )

  return (
    <section
      className="flow-card"
      role="dialog"
      aria-modal="true"
      aria-labelledby="capture-title"
    >
      <header className="flow-head">
        <div>
          <h2 id="capture-title">Capturando ideia</h2>
          <p>Fale livremente. Nada foi salvo ainda.</p>
        </div>
        <button
          type="button"
          className="button ghost icon"
          onClick={controller.requestCancel}
          aria-label="Cancelar captura"
        >
          ×
        </button>
      </header>

      <div className="flow-body recording-stage">
        <div className="record-orb">
          <span className="mic-shape" aria-hidden="true" />
        </div>
        <div className="record-time" data-testid="record-time">
          {formatClock(elapsedMs)}
        </div>
        <div
          className="waveform"
          role="img"
          aria-label={`Nível do microfone: ${Math.round(level * 100)} por cento`}
        >
          {Array.from({ length: WAVEFORM_BARS }, (_, index) => {
            // A fixed profile scaled by the real RMS: the shape reads as a
            // waveform while the amplitude stays truthful about the input.
            const profile = 0.35 + 0.65 * Math.abs(Math.sin((index + 1) * 0.7))
            const height = Math.max(3, Math.round(level * profile * 58))
            return <span key={index} style={{ ['--h' as string]: `${height}px` }} />
          })}
        </div>
        <div className="signal-caption">
          {snapshot.capture.deviceName ?? 'Microfone principal'} · gravando · áudio temporário
          {' · '}
          resta {formatClock(remainingSeconds * 1000)} do limite de{' '}
          {LIMITS.captureMaxSeconds / 60} minutos
        </div>
      </div>

      <footer className="flow-actions">
        <button type="button" className="button" onClick={controller.requestCancel}>
          Cancelar
        </button>
        <button
          type="button"
          className="button record"
          onClick={() => void controller.stop()}
          data-testid="stop-capture"
        >
          ■ Parar e transcrever
        </button>
      </footer>
    </section>
  )
}

function TranscribingStage({ controller }: CaptureOverlayProps) {
  return (
    <section
      className="flow-card"
      role="dialog"
      aria-modal="true"
      aria-labelledby="transcribing-title"
    >
      <div className="flow-body processing">
        <div>
          <div className="spinner" style={{ marginInline: 'auto' }} aria-hidden="true" />
          <h2 id="transcribing-title">Transformando voz em texto</h2>
          <p className="lede" role="status">
            Whisper local · pt-BR · o áudio não sai desta máquina
          </p>
          <button
            type="button"
            className="button ghost small"
            style={{ marginTop: 18 }}
            onClick={controller.requestCancel}
          >
            Cancelar processamento
          </button>
        </div>
      </div>
    </section>
  )
}

function FailureStage({ controller }: CaptureOverlayProps) {
  const failure = controller.snapshot.capture.failure

  return (
    <section
      className="flow-card"
      role="dialog"
      aria-modal="true"
      aria-labelledby="capture-failure-title"
    >
      <header className="flow-head">
        <div>
          <h2 id="capture-failure-title">Não foi possível transcrever</h2>
          <p>{failure?.message ?? 'O modelo local não respondeu.'}</p>
        </div>
      </header>

      <div className="flow-body">
        <div className="privacy-note error" role="alert">
          <strong aria-hidden="true">!</strong>
          <span>
            Nenhum item parcial foi criado.
            {failure?.retryable
              ? ' O áudio temporário ainda está disponível para uma nova tentativa.'
              : ' O áudio temporário já foi removido.'}
          </span>
        </div>
      </div>

      <footer className="flow-actions">
        <button
          type="button"
          className="button danger"
          onClick={() => void controller.confirmDiscard()}
        >
          Descartar
        </button>
        {/* A missing model is not a transcription problem: the valid action is
            to install it, with size and origin stated before the download. */}
        {failure?.code === 'model_missing' ? (
          <button
            type="button"
            className="button"
            disabled={controller.installingModels}
            onClick={() => void controller.installModels()}
            data-testid="install-models"
          >
            {controller.installingModels
              ? 'Baixando…'
              : 'Baixar transcritor local (≈ 190 MB)'}
          </button>
        ) : null}
        {failure?.retryable ? (
          <button
            type="button"
            className="button primary"
            onClick={() => void controller.retryTranscription()}
          >
            Tentar novamente
          </button>
        ) : (
          <button
            type="button"
            className="button primary"
            onClick={() => void controller.recordAgain()}
          >
            Gravar novamente
          </button>
        )}
      </footer>
    </section>
  )
}

function ResultStage({ controller }: CaptureOverlayProps) {
  const { snapshot, finalText, keepAudio, pendingIntent } = controller
  const result = snapshot.capture.result
  const textareaId = useId()
  const keepId = useId()
  const insertionHintId = useId()
  const busy = pendingIntent !== null
  const emptyText = finalText.trim().length === 0

  if (!result) return null

  return (
    <section
      className="flow-card"
      role="dialog"
      aria-modal="true"
      aria-labelledby="capture-result-title"
      data-testid="capture-result"
    >
      <header className="flow-head">
        <div>
          <div className="eyebrow">Transcrição pronta</div>
          <h2 id="capture-result-title">Revise antes de usar</h2>
          <p>O original permanece separado das suas correções.</p>
        </div>
        <button
          type="button"
          className="button ghost icon"
          onClick={controller.requestCancel}
          disabled={busy}
          aria-label="Descartar resultado"
        >
          ×
        </button>
      </header>

      <div className="flow-body">
        <div className="transcript-grid">
          <div>
            <label className="sr-only" htmlFor={textareaId}>
              Texto final
            </label>
            <textarea
              id={textareaId}
              className="textarea transcript-editor"
              value={finalText}
              maxLength={LIMITS.ideaTextMaxChars}
              onChange={(event) => controller.setFinalText(event.target.value)}
              data-testid="final-text"
            />
          </div>
          <aside className="transcript-meta">
            <div className="meta-line">
              <span>Duração</span>
              <strong>{formatClock(result.durationMs)}</strong>
            </div>
            <div className="meta-line">
              <span>Idioma</span>
              <strong>{result.language}</strong>
            </div>
            <div className="meta-line">
              <span>Destino</span>
              <strong>Somente local</strong>
            </div>
          </aside>
        </div>

        <div className="source-block">
          <small>Transcrição bruta · somente leitura</small>
          <p data-testid="raw-transcript">{result.rawTranscript}</p>
        </div>

        {/* F6: audio is discarded by default and only Keep makes it durable. */}
        <label className="privacy-note" htmlFor={keepId}>
          <input
            id={keepId}
            type="checkbox"
            checked={keepAudio}
            disabled={!result.audioAvailable || busy}
            onChange={(event) => controller.setKeepAudio(event.target.checked)}
            data-testid="keep-audio"
          />
          <span>
            <strong>Manter o áudio original desta ideia</strong>
            <br />
            {result.audioAvailable
              ? 'Sem marcar, o áudio é apagado assim que você salva ou fecha.'
              : 'O áudio temporário já não está disponível.'}
          </span>
        </label>

        <p className="hint" id={insertionHintId} data-testid="capture-insert-hint">
          {snapshot.capture.canInsert
            ? 'Inserir volta ao campo que tinha foco e cola uma vez, sem pressionar Enter.'
            : 'Para inserir direto, inicie a captura por atalho enquanto o cursor estiver em um campo de texto. Copiar continua disponível.'}
        </p>
      </div>

      <footer className="flow-actions">
        <button
          type="button"
          className="button ghost"
          disabled={busy}
          onClick={() => void controller.recordAgain()}
        >
          Gravar novamente
        </button>
        <button
          type="button"
          className="button"
          disabled={busy || emptyText}
          onClick={() => void controller.copy()}
          data-testid="capture-copy"
        >
          Copiar
        </button>
        <button
          type="button"
          className="button"
          disabled={busy || emptyText}
          onClick={() => void controller.save({ copyToClipboard: false })}
          data-testid="capture-save"
        >
          {pendingIntent === 'save' ? 'Salvando…' : 'Salvar'}
        </button>
        <button
          type="button"
          className="button"
          disabled={busy || emptyText}
          onClick={() => void controller.save({ copyToClipboard: true })}
          data-testid="capture-copy-save"
        >
          {pendingIntent === 'copy-save' ? 'Salvando…' : 'Copiar e salvar'}
        </button>
        <button
          type="button"
          className="button primary"
          disabled={busy || emptyText || !snapshot.capture.canInsert}
          onClick={() => void controller.insert()}
          aria-describedby={insertionHintId}
          data-testid="capture-insert"
        >
          {pendingIntent === 'insert' ? 'Inserindo…' : 'Inserir no campo anterior'}
        </button>
      </footer>
    </section>
  )
}

function DiscardConfirm({ controller }: CaptureOverlayProps) {
  const recording = controller.snapshot.capture.stage === 'recording'

  return (
    <div className="modal-backdrop">
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="discard-title"
        data-testid="discard-confirm"
      >
        <div className="modal-content">
          <h2 id="discard-title">
            {recording ? 'Descartar esta gravação?' : 'Descartar este resultado?'}
          </h2>
          <p className="lede">
            O áudio temporário será removido e nenhuma ideia será criada.
          </p>
        </div>
        <div className="modal-actions">
          <button type="button" className="button" onClick={controller.dismissCancel}>
            Continuar
          </button>
          <button
            type="button"
            className="button danger"
            onClick={() => void controller.confirmDiscard()}
            data-testid="confirm-discard"
          >
            {recording ? 'Descartar gravação' : 'Descartar resultado'}
          </button>
        </div>
      </div>
    </div>
  )
}
