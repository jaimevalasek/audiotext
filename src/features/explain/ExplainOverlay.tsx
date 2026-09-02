import { useEffect, useId, useRef } from 'react'
import { AudioPlayer } from '../speak/AudioPlayer'
import { bridge } from '../../lib/bridge'
import type { ExplainController } from './useExplain'
import type { ExplainFailureCode } from '../../lib/types'

interface ExplainOverlayProps {
  controller: ExplainController
  /** Opens Settings, for the failures whose recovery lives there. */
  onOpenSettings: () => void
}

/**
 * The explain quick flow: preview, generating, result and failure.
 *
 * The rule that shapes every stage is that the user must be able to see, at the
 * moment it matters, what text is leaving this machine and where it is going.
 * The destination is on screen in the preview, during the request and on the
 * result — trusted mode removes a click, never the sentence.
 *
 * Nothing here renders markup. The explanation and the source are placed as
 * text nodes, so a provider answering with `<script>` produces the characters
 * `<script>` on screen and nothing else (AC-AAT-explain-03).
 */
export function ExplainOverlay({ controller, onOpenSettings }: ExplainOverlayProps) {
  const stage = controller.snapshot.stage
  const open = stage !== 'idle'
  const layerRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      void controller.cancel()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [controller, open])

  useEffect(() => {
    if (!open) return
    const focusable = layerRef.current?.querySelector<HTMLElement>(
      'button, textarea, input, [href], select, [tabindex]:not([tabindex="-1"])',
    )
    focusable?.focus()
  }, [open, stage])

  if (!open) return null

  return (
    <div className="overlay-layer open" ref={layerRef} data-testid="explain-overlay">
      {stage === 'preview' ? <PreviewStage controller={controller} /> : null}
      {stage === 'generating' ? <GeneratingStage controller={controller} /> : null}
      {stage === 'result' ? <ResultStage controller={controller} /> : null}
      {stage === 'failed' ? (
        <FailureStage controller={controller} onOpenSettings={onOpenSettings} />
      ) : null}
    </div>
  )
}

/** Shared by every stage that can still send or has just sent. */
function DestinationLine({ destination }: { destination: string }) {
  return (
    <div className="meta-line">
      <span>Destino</span>
      <strong data-testid="explain-destination">{destination}</strong>
    </div>
  )
}

function SourceBlock({ controller }: { controller: ExplainController }) {
  const { sourcePreview, sourceChars, previewTruncated } = controller.snapshot
  return (
    <div className="source-block">
      <small>
        Texto copiado · somente leitura ·{' '}
        {previewTruncated
          ? `mostrando os primeiros 2.000 de ${sourceChars.toLocaleString('pt-BR')} caracteres`
          : `${sourceChars.toLocaleString('pt-BR')} caracteres`}
      </small>
      <p data-testid="explain-source">{sourcePreview}</p>
    </div>
  )
}

function PreviewStage({ controller }: { controller: ExplainController }) {
  const { snapshot, remember, pending } = controller
  const rememberId = useId()
  const busy = pending !== null

  return (
    <section
      className="flow-card"
      role="dialog"
      aria-modal="true"
      aria-labelledby="explain-preview-title"
      data-testid="explain-preview"
    >
      <header className="flow-head">
        <div>
          <div className="eyebrow">
            {snapshot.firstUse ? 'Primeiro envio para este destino' : 'Revisar antes de enviar'}
          </div>
          <h2 id="explain-preview-title">Explicar o texto copiado</h2>
          <p>Nada foi enviado ainda. Você decide.</p>
        </div>
        <button
          type="button"
          className="button ghost icon"
          onClick={() => void controller.cancel()}
          aria-label="Cancelar explicação"
        >
          ×
        </button>
      </header>

      <div className="flow-body">
        <SourceBlock controller={controller} />

        <aside className="transcript-meta">
          <DestinationLine destination={snapshot.destination} />
          <div className="meta-line">
            <span>O que sai daqui</span>
            <strong>Somente este texto</strong>
          </div>
        </aside>

        <div className="privacy-note" role="note">
          <strong aria-hidden="true">!</strong>
          <span data-testid="explain-transmission-warning">
            Ao enviar, este texto sai desta máquina para o destino acima. Cancelar
            depois do envio interrompe o uso da resposta, mas <strong>não recolhe</strong>{' '}
            o que já foi transmitido.
          </span>
        </div>

        {/* Trusted mode is offered here, next to the thing it turns off, rather
            than buried in Settings where its consequence is invisible. */}
        <label className="privacy-note" htmlFor={rememberId}>
          <input
            id={rememberId}
            type="checkbox"
            checked={remember}
            disabled={busy}
            onChange={(event) => controller.setRemember(event.target.checked)}
            data-testid="explain-remember"
          />
          <span>
            <strong>Não perguntar novamente para este destino</strong>
            <br />
            O envio passa a começar direto, com o destino ainda visível. Vale só
            para {snapshot.destination} e se desfaz sozinho se você mudar provedor,
            endereço ou modelo.
          </span>
        </label>
      </div>

      <footer className="flow-actions">
        <button
          type="button"
          className="button"
          disabled={busy}
          onClick={() => void controller.cancel()}
          data-testid="explain-cancel"
        >
          Cancelar
        </button>
        <button
          type="button"
          className="button primary"
          disabled={busy}
          onClick={() => void controller.confirm()}
          data-testid="explain-send"
        >
          {pending === 'send' ? 'Enviando…' : 'Enviar e explicar'}
        </button>
      </footer>
    </section>
  )
}

function GeneratingStage({ controller }: { controller: ExplainController }) {
  const { snapshot } = controller

  return (
    <section
      className="flow-card"
      role="dialog"
      aria-modal="true"
      aria-labelledby="explain-generating-title"
      data-testid="explain-generating"
    >
      <div className="flow-body processing">
        <div>
          <div className="spinner" style={{ marginInline: 'auto' }} aria-hidden="true" />
          <h2 id="explain-generating-title">Gerando a explicação</h2>
          <p className="lede" role="status">
            Destino: <strong data-testid="explain-destination">{snapshot.destination}</strong>
          </p>
          <p className="hint">
            {snapshot.transmitted
              ? 'O texto já foi enviado. Cancelar descarta a resposta, mas não recolhe o envio.'
              : 'Preparando o envio.'}
          </p>
          <button
            type="button"
            className="button ghost small"
            style={{ marginTop: 18 }}
            onClick={() => void controller.cancel()}
            data-testid="explain-cancel"
          >
            Cancelar
          </button>
        </div>
      </div>
    </section>
  )
}

function ResultStage({ controller }: { controller: ExplainController }) {
  const { snapshot, pending } = controller
  const result = snapshot.result
  const busy = pending !== null

  if (!result) return null

  return (
    <section
      className="flow-card"
      role="dialog"
      aria-modal="true"
      aria-labelledby="explain-result-title"
      data-testid="explain-result"
    >
      <header className="flow-head">
        <div>
          <div className="eyebrow">Texto gerado</div>
          <h2 id="explain-result-title">Explicação</h2>
          <p>
            Escrito por um modelo, não por você. A fonte continua abaixo, separada.
          </p>
        </div>
        <button
          type="button"
          className="button ghost icon"
          onClick={() => void controller.cancel()}
          aria-label="Fechar explicação"
        >
          ×
        </button>
      </header>

      <div className="flow-body">
        {/* The label is text, not a colour: a badge alone would not tell a
            screen reader that this paragraph was generated (AC-AAT-experience-02). */}
        <div className="generated-block">
          <small data-testid="explain-provenance">
            Gerado por {result.generatedBy}
          </small>
          <p className="generated-text" data-testid="explain-explanation">
            {result.explanation}
          </p>
        </div>

        {/* Listening sits beside the explanation and never in front of it: a
            voice that is unavailable must not cost the user Copy or Save
            (AC-AAT-speak-04). */}
        <AudioPlayer onPrepare={() => bridge.prepareSpeech(result.explanation)} />

        <SourceBlock controller={controller} />
      </div>

      <footer className="flow-actions">
        <button
          type="button"
          className="button ghost"
          disabled={busy}
          onClick={() => void controller.regenerate()}
          data-testid="explain-regenerate"
        >
          {pending === 'regenerate' ? 'Gerando…' : 'Gerar de novo'}
        </button>
        <button
          type="button"
          className="button"
          disabled={busy}
          onClick={() => void controller.copy()}
          data-testid="explain-copy"
        >
          Copiar explicação
        </button>
        <button
          type="button"
          className="button primary"
          disabled={busy}
          onClick={() => void controller.save()}
          data-testid="explain-save"
        >
          {pending === 'save' ? 'Salvando…' : 'Salvar com a fonte'}
        </button>
      </footer>
    </section>
  )
}

/** Failures whose only real recovery is in Settings, not another attempt. */
const SETTINGS_RECOVERY: ReadonlySet<ExplainFailureCode> = new Set([
  'llm_not_configured',
  'llm_endpoint_rejected',
  'llm_key_missing',
  'llm_unauthorized',
  'secret_store_failed',
])

function FailureStage({
  controller,
  onOpenSettings,
}: {
  controller: ExplainController
  onOpenSettings: () => void
}) {
  const failure = controller.snapshot.failure
  const busy = controller.pending !== null
  const settingsFixes = failure ? SETTINGS_RECOVERY.has(failure.code) : false

  return (
    <section
      className="flow-card"
      role="dialog"
      aria-modal="true"
      aria-labelledby="explain-failure-title"
      data-testid="explain-failure"
    >
      <header className="flow-head">
        <div>
          <h2 id="explain-failure-title">Não foi possível explicar</h2>
          <p>{failure?.message ?? 'O provedor não respondeu.'}</p>
        </div>
      </header>

      <div className="flow-body">
        <div className="privacy-note error" role="alert">
          <strong aria-hidden="true">!</strong>
          <span data-testid="explain-failure-note">
            Nenhuma ideia foi criada e o texto copiado continua aqui.
            {failure?.transmitted
              ? ' O texto já havia sido enviado ao provedor; a resposta foi descartada.'
              : ' Nada saiu desta máquina.'}
          </span>
        </div>

        <SourceBlock controller={controller} />
      </div>

      <footer className="flow-actions">
        <button
          type="button"
          className="button"
          onClick={() => void controller.cancel()}
          data-testid="explain-cancel"
        >
          Descartar
        </button>
        {settingsFixes ? (
          <button
            type="button"
            className="button"
            onClick={onOpenSettings}
            data-testid="explain-open-settings"
          >
            Abrir Configurações
          </button>
        ) : null}
        <button
          type="button"
          className="button primary"
          disabled={busy}
          onClick={() => void controller.regenerate()}
          data-testid="explain-retry"
        >
          {controller.pending === 'regenerate' ? 'Tentando…' : 'Tentar novamente'}
        </button>
      </footer>
    </section>
  )
}
