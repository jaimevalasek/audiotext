import { useCallback, useEffect, useState } from 'react'
import type { ExportOutcome, RestoreOutcome } from '../../lib/types'

/**
 * Data and privacy (CAP-AAT-data).
 *
 * Three things live here and they are deliberately on the same screen: what
 * leaves the machine when you export, what comes back when you restore, and
 * what the app writes down about you while you use it. A privacy claim the user
 * cannot check is a claim, so the log is readable right here.
 */

export interface DataSettingsProps {
  exportsDir: string
  /** Rejects with the boundary message; the caller turns it into a notice. */
  onExport: () => Promise<ExportOutcome>
  onRestore: (path: string) => Promise<RestoreOutcome>
  onCopyPath: (path: string) => Promise<void>
  onReadLog: (limit: number) => Promise<string[]>
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

export function DataSettings({
  exportsDir,
  onExport,
  onRestore,
  onCopyPath,
  onReadLog,
}: DataSettingsProps) {
  const [busy, setBusy] = useState(false)
  const [exported, setExported] = useState<ExportOutcome | null>(null)
  const [restorePath, setRestorePath] = useState('')
  const [restored, setRestored] = useState<RestoreOutcome | null>(null)
  const [restoreError, setRestoreError] = useState<string | null>(null)
  const [logLines, setLogLines] = useState<string[]>([])
  const [logOpen, setLogOpen] = useState(false)

  const refreshLog = useCallback(async () => {
    setLogLines(await onReadLog(50))
  }, [onReadLog])

  useEffect(() => {
    if (!logOpen) return
    void refreshLog()
  }, [logOpen, refreshLog])

  const runExport = () => {
    setBusy(true)
    void (async () => {
      try {
        setExported(await onExport())
      } finally {
        setBusy(false)
      }
    })()
  }

  const runRestore = () => {
    setBusy(true)
    setRestoreError(null)
    void (async () => {
      try {
        setRestored(await onRestore(restorePath))
      } catch (error) {
        setRestored(null)
        setRestoreError(error instanceof Error ? error.message : 'O pacote não pôde ser lido.')
      } finally {
        setBusy(false)
      }
    })()
  }

  return (
    <div className="settings-section" data-testid="data-settings">
      <h2>Dados e privacidade</h2>

      <section className="property-panel">
        <h3>Exportar a biblioteca</h3>
        {/* The warning is the point of the section, so it comes before the
            button rather than after the click (AC-AAT-data-03). */}
        <p className="lede" data-testid="export-warning">
          O pacote é um arquivo <strong>.zip legível</strong>: qualquer pessoa com
          acesso a ele lê suas ideias, a transcrição bruta, o texto colado e ouve os
          áudios mantidos. Ele é uma cópia — apagar uma ideia aqui depois não apaga
          nada dentro de um pacote que já foi gerado. Nada é enviado para lugar
          nenhum; o arquivo fica nesta máquina.
        </p>
        <p className="hint">
          Chaves, destino do provedor, consentimento, atalhos, modelos baixados e
          este registro de eventos <strong>não</strong> entram no pacote.
        </p>
        <p className="hint" data-testid="exports-dir">
          Os pacotes são gravados em <code>{exportsDir}</code>
        </p>

        <button
          type="button"
          className="button primary"
          onClick={runExport}
          disabled={busy}
          data-testid="export-run"
        >
          {busy ? 'Gerando…' : 'Exportar agora'}
        </button>

        {exported ? (
          <div className="result-note" data-testid="export-result">
            <p>
              Pacote gerado com {exported.counts.ideas} ideia(s),{' '}
              {exported.counts.collections} coleção(ões) e {exported.counts.audio}{' '}
              áudio(s) — {formatBytes(exported.bytes)}.
            </p>
            <p className="mono-path">{exported.path}</p>
            <button
              type="button"
              className="button"
              onClick={() => void onCopyPath(exported.path)}
              data-testid="export-copy-path"
            >
              Copiar caminho
            </button>
          </div>
        ) : null}
      </section>

      <section className="property-panel">
        <h3>Restaurar de um pacote</h3>
        <p className="lede">
          A restauração <strong>acrescenta</strong>. Uma ideia que já existe aqui
          nunca é sobrescrita: se o pacote trouxer uma versão diferente da mesma
          ideia, ela é listada para você decidir, e o que está nesta máquina fica
          como está.
        </p>
        <label className="field">
          <span className="field-label">Caminho do pacote (.zip)</span>
          <input
            type="text"
            className="input"
            value={restorePath}
            placeholder={`${exportsDir}\\audiotext-20260813-120000.zip`}
            onChange={(event) => setRestorePath(event.target.value)}
            data-testid="restore-path"
          />
        </label>
        <p className="hint">
          Copie o caminho do arquivo no Explorer (Shift + botão direito → “Copiar
          como caminho”) e cole aqui.
        </p>
        <button
          type="button"
          className="button"
          onClick={runRestore}
          disabled={busy || restorePath.trim() === ''}
          data-testid="restore-run"
        >
          {busy ? 'Restaurando…' : 'Restaurar'}
        </button>

        {restoreError ? (
          <p className="error-note" role="alert" data-testid="restore-error">
            {restoreError}
          </p>
        ) : null}

        {restored ? (
          <div className="result-note" data-testid="restore-result">
            <p>
              {restored.ideasAdded} ideia(s) adicionada(s), {restored.ideasIdentical}{' '}
              já estavam aqui, {restored.audioRestored} áudio(s) restaurado(s).
            </p>
            {restored.conflicts.length > 0 ? (
              <div data-testid="restore-conflicts">
                <p>
                  {restored.conflicts.length} ideia(s) do pacote têm o mesmo
                  identificador de ideias daqui, com conteúdo diferente. Nada foi
                  sobrescrito:
                </p>
                <ul className="conflict-list">
                  {restored.conflicts.map((id) => (
                    <li key={id} className="mono-path">
                      {id}
                    </li>
                  ))}
                </ul>
              </div>
            ) : (
              <p className="hint">Nenhum conflito.</p>
            )}
          </div>
        ) : null}
      </section>

      <section className="property-panel">
        <h3>O que este aplicativo registra</h3>
        <p className="lede">
          O registro local guarda apenas <strong>estados, códigos, durações e
          tamanhos</strong>. Nunca o áudio, o texto transcrito, o que você colou, a
          explicação gerada ou qualquer credencial. Ele está aqui para você conferir.
        </p>
        <button
          type="button"
          className="button"
          onClick={() => setLogOpen((open) => !open)}
          aria-expanded={logOpen}
          data-testid="log-toggle"
        >
          {logOpen ? 'Ocultar registro' : 'Ver o registro'}
        </button>

        {logOpen ? (
          <div className="log-view" data-testid="log-view">
            {logLines.length === 0 ? (
              <p className="hint">Nada registrado ainda nesta máquina.</p>
            ) : (
              <ol className="log-lines">
                {logLines.map((line, index) => (
                  <li key={`${index}-${line}`} className="mono-path">
                    {line}
                  </li>
                ))}
              </ol>
            )}
          </div>
        ) : null}
      </section>
    </div>
  )
}
