import { useCallback, useEffect, useState } from 'react'
import { BridgeError, bridge, onAssetProgress } from '../../lib/bridge'
import { THEME_PREFERENCES, type ThemePreference } from '../../lib/theme'
import {
  LIMITS,
  type AppSettings,
  type AssetProgress,
  type HotkeyRegistration,
  type LlmStatus,
  type ManagedAsset,
  type ProviderDetail,
  type ProviderReadiness,
  type ProviderTestResult,
} from '../../lib/types'

type Tone = 'success' | 'error' | 'neutral'

interface SettingsPageProps {
  settings: AppSettings
  hotkeys: HotkeyRegistration[]
  llm: LlmStatus
  onSettingsChanged: (settings: AppSettings, hotkeys?: HotkeyRegistration[]) => void
  onLlmChanged: (llm: LlmStatus) => void
  onNotice: (message: string, tone: Tone) => void
  /**
   * Panels that own their own boundary calls — data and privacy today. They
   * hang here rather than being imported by this file so that a panel about
   * exporting the library does not become a reason for the settings page to
   * know about backups.
   */
  children?: React.ReactNode
}

/**
 * Settings as far as the delivered phases promise: appearance, the two
 * accelerators and the one external destination. Microphone, model management
 * and data export arrive with their own phases and absorb these panels rather
 * than replacing them.
 */
export function SettingsPage({
  settings,
  hotkeys,
  llm,
  onSettingsChanged,
  onLlmChanged,
  onNotice,
  children,
}: SettingsPageProps) {
  return (
    <section className="view">
      <div className="view-head">
        <div>
          <div className="eyebrow">Controle local</div>
          <h1>Configurações</h1>
          <p className="lede">
            Tudo aqui é decidido nesta máquina e gravado no mesmo arquivo de
            configurações que o aplicativo lê ao abrir.
          </p>
        </div>
      </div>

      <div className="settings-stack">
        <AppearancePanel
          theme={settings.theme}
          onSaved={(next) => onSettingsChanged(next)}
          onNotice={onNotice}
        />
        <HotkeysPanel
          settings={settings}
          hotkeys={hotkeys}
          onSaved={(next, registrations) => onSettingsChanged(next, registrations)}
          onNotice={onNotice}
        />
        <LanguageProviderPanel llm={llm} onSaved={onLlmChanged} onNotice={onNotice} />
        <ProvidersPanel llm={llm} onNotice={onNotice} />
        {children}
      </div>
    </section>
  )
}

const THEME_LABEL: Record<ThemePreference, string> = {
  light: 'Claro',
  dark: 'Escuro',
  system: 'Sistema',
}

const THEME_HINT: Record<ThemePreference, string> = {
  light: 'A direção original: papel técnico, tinta escura.',
  dark: 'A mesma direção sob luz de lâmpada.',
  system: 'Acompanha o tema do Windows, inclusive se você trocar com o app aberto.',
}

interface AppearancePanelProps {
  theme: ThemePreference
  onSaved: (settings: AppSettings) => void
  onNotice: (message: string, tone: Tone) => void
}

/**
 * The choice is written by Rust and only then applied, so what the window shows
 * is what survived to disk. Optimistically repainting first would make a failed
 * write look like it worked until the next restart contradicted it.
 */
function AppearancePanel({ theme, onSaved, onNotice }: AppearancePanelProps) {
  const [saving, setSaving] = useState<ThemePreference | null>(null)

  const choose = async (next: ThemePreference) => {
    if (next === theme || saving) return
    setSaving(next)
    try {
      onSaved(await bridge.updateTheme(next))
    } catch (error) {
      const message =
        error instanceof BridgeError ? error.message : 'Não foi possível salvar o tema.'
      onNotice(message, 'error')
    } finally {
      setSaving(null)
    }
  }

  return (
    <div className="panel">
      <div className="panel-head">
        <h2>Aparência</h2>
        <p className="lede">
          A escolha vale para a janela inteira, incluindo a captura e a leitura de
          uma ideia.
        </p>
      </div>

      <div
        className="theme-choice"
        role="radiogroup"
        aria-label="Tema da janela"
        data-testid="theme-choice"
      >
        {THEME_PREFERENCES.map((option) => (
          <button
            key={option}
            type="button"
            role="radio"
            aria-checked={option === theme}
            className={option === theme ? 'theme-option active' : 'theme-option'}
            disabled={saving !== null}
            onClick={() => void choose(option)}
            data-testid={`theme-${option}`}
          >
            <span className={`theme-swatch ${option}`} aria-hidden="true" />
            <span className="theme-name">{THEME_LABEL[option]}</span>
            <span className="theme-hint">{THEME_HINT[option]}</span>
          </button>
        ))}
      </div>
    </div>
  )
}

interface HotkeysPanelProps {
  settings: AppSettings
  hotkeys: HotkeyRegistration[]
  onSaved: (settings: AppSettings, hotkeys: HotkeyRegistration[]) => void
  onNotice: (message: string, tone: Tone) => void
}

/**
 * Hotkey remapping (AC-AAT-standalone-03).
 *
 * The shipped defaults live in the `Ctrl+Alt+*` family because AIOSON Capture,
 * resident on the same machine, already owns `Ctrl+Shift+Space`. Two apps
 * racing for one accelerator means one of them silently never fires.
 */
function HotkeysPanel({ settings, hotkeys, onSaved, onNotice }: HotkeysPanelProps) {
  const [capture, setCapture] = useState(settings.captureHotkey)
  const [explain, setExplain] = useState(settings.explainHotkey)
  const [saving, setSaving] = useState(false)

  const duplicated = capture.trim().toLowerCase() === explain.trim().toLowerCase()
  const registrationFor = (accelerator: string) =>
    hotkeys.find((hotkey) => hotkey.accelerator === accelerator)

  const submit = async () => {
    setSaving(true)
    try {
      const registrations = await bridge.updateHotkeys(capture.trim(), explain.trim())
      onSaved(
        {
          ...settings,
          captureHotkey: capture.trim(),
          explainHotkey: explain.trim(),
        },
        registrations,
      )
      const refused = registrations.filter((registration) => !registration.registered)
      if (refused.length === 0) {
        onNotice('Atalhos atualizados', 'success')
      } else {
        onNotice(
          `${refused.length === 1 ? 'Um atalho não pôde' : 'Os atalhos não puderam'} ser registrado. O tray continua abrindo os mesmos fluxos.`,
          'error',
        )
      }
    } catch (error) {
      const message =
        error instanceof BridgeError ? error.message : 'Não foi possível salvar os atalhos.'
      onNotice(message, 'error')
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="panel">
      <div className="panel-head">
        <h2>Atalhos</h2>
        <p className="lede">
          Os defaults evitam o AIOSON Capture e combinações comuns de copiar em
          terminais. Se o Windows recusar um atalho, o tray continua sendo o
          caminho de recuperação.
        </p>
      </div>

      <div className="hotkey-grid">
        <div className="control">
          <label htmlFor="capture-hotkey">Capturar ideia</label>
          <input
            id="capture-hotkey"
            className="field"
            value={capture}
            maxLength={64}
            onChange={(event) => setCapture(event.target.value)}
          />
          <RegistrationHint registration={registrationFor(settings.captureHotkey)} />
        </div>

        <div className="control">
          <label htmlFor="explain-hotkey">Explicar clipboard</label>
          <input
            id="explain-hotkey"
            className="field"
            value={explain}
            maxLength={64}
            onChange={(event) => setExplain(event.target.value)}
          />
          <RegistrationHint registration={registrationFor(settings.explainHotkey)} />
        </div>

        {duplicated ? (
          <p className="hint" role="alert" data-testid="hotkey-duplicate">
            Os dois atalhos precisam ser combinações diferentes.
          </p>
        ) : null}

        <button
          type="button"
          className="button primary"
          style={{ justifySelf: 'start' }}
          disabled={saving || duplicated}
          onClick={() => void submit()}
          data-testid="save-hotkeys"
        >
          {saving ? 'Salvando…' : 'Salvar atalhos'}
        </button>
      </div>
    </div>
  )
}

function RegistrationHint({ registration }: { registration: HotkeyRegistration | undefined }) {
  if (!registration) return null
  if (registration.registered) {
    return <span className="hint">Registrado no Windows.</span>
  }
  // Static descriptive text, not a live region: announcing it as status would
  // make a screen reader repeat it on every unrelated re-render.
  return (
    <span className="hint" data-testid="hotkey-registration-hint">
      {registration.conflictReason ?? 'O Windows recusou este atalho.'}
    </span>
  )
}

interface LanguageProviderPanelProps {
  llm: LlmStatus
  onSaved: (llm: LlmStatus) => void
  onNotice: (message: string, tone: Tone) => void
}

/**
 * The one place in the app that configures sending text off this machine.
 *
 * Three separate operations, deliberately not one Save button: the destination
 * is persisted in `settings.json`, the key goes to the Windows Credential
 * Manager, and trusted mode is a consent decision. Collapsing them would hide
 * which of the three a click is actually changing — and a destination change is
 * the one that silently revokes the other two.
 */
function LanguageProviderPanel({ llm, onSaved, onNotice }: LanguageProviderPanelProps) {
  const [label, setLabel] = useState(llm.providerLabel)
  const [endpoint, setEndpoint] = useState(llm.endpoint)
  const [model, setModel] = useState(llm.model)
  const [key, setKey] = useState('')
  const [busy, setBusy] = useState<'destination' | 'key' | 'trusted' | null>(null)

  const destinationChanged =
    label.trim() !== llm.providerLabel ||
    endpoint.trim() !== llm.endpoint ||
    model.trim() !== llm.model

  const run = async (
    intent: 'destination' | 'key' | 'trusted',
    action: () => Promise<LlmStatus>,
    success: string,
    fallback: string,
  ) => {
    if (busy) return
    setBusy(intent)
    try {
      onSaved(await action())
      onNotice(success, 'success')
    } catch (error) {
      const message = error instanceof BridgeError ? error.message : fallback
      onNotice(message, 'error')
    } finally {
      setBusy(null)
    }
  }

  return (
    <div className="panel">
      <div className="panel-head">
        <h2>Linguagem externa</h2>
        <p className="lede">
          É o único ponto do aplicativo que envia texto para fora desta máquina, e
          só quando você aciona Explicar clipboard. A transcrição por voz continua
          inteiramente local.
        </p>
      </div>

      <div className="hotkey-grid">
        <div className="control">
          <label htmlFor="llm-label">Provedor</label>
          <input
            id="llm-label"
            className="field"
            value={label}
            maxLength={LIMITS.llmProviderLabelMaxChars}
            placeholder="Como você chama este provedor"
            onChange={(event) => setLabel(event.target.value)}
          />
        </div>

        <div className="control">
          <label htmlFor="llm-endpoint">Endereço</label>
          <input
            id="llm-endpoint"
            className="field"
            value={endpoint}
            maxLength={LIMITS.llmEndpointMaxChars}
            placeholder="https://…/v1/chat/completions"
            onChange={(event) => setEndpoint(event.target.value)}
            data-testid="llm-endpoint"
          />
          <span className="hint">
            HTTPS em qualquer lugar; HTTP só em localhost, para um modelo rodando
            nesta máquina.
          </span>
        </div>

        <div className="control">
          <label htmlFor="llm-model">Modelo</label>
          <input
            id="llm-model"
            className="field"
            value={model}
            maxLength={LIMITS.llmModelMaxChars}
            onChange={(event) => setModel(event.target.value)}
            data-testid="llm-model"
          />
        </div>

        {destinationChanged && llm.consentGranted ? (
          <p className="hint" role="alert" data-testid="llm-revocation-warning">
            Salvar um destino diferente cancela a autorização atual. O próximo
            Explicar clipboard volta a mostrar o texto e o destino antes de enviar.
          </p>
        ) : null}

        <button
          type="button"
          className="button primary"
          style={{ justifySelf: 'start' }}
          disabled={busy !== null || !destinationChanged}
          onClick={() =>
            void run(
              'destination',
              () => bridge.updateLlm(label.trim(), endpoint.trim(), model.trim()),
              'Destino atualizado',
              'Não foi possível salvar o destino.',
            )
          }
          data-testid="save-llm-destination"
        >
          {busy === 'destination' ? 'Salvando…' : 'Salvar destino'}
        </button>
      </div>

      <div className="hotkey-grid">
        <div className="control">
          <label htmlFor="llm-key">Chave de API</label>
          <input
            id="llm-key"
            className="field"
            type="password"
            value={key}
            maxLength={LIMITS.llmKeyMaxChars}
            autoComplete="off"
            placeholder={llm.hasKey ? 'Uma chave já está salva' : ''}
            onChange={(event) => setKey(event.target.value)}
            data-testid="llm-key"
          />
          {/* Written to the Credential Manager and never read back. The app can
              say whether one exists; it cannot show you which. */}
          <span className="hint" data-testid="llm-key-state">
            {llm.hasKey
              ? 'Guardada no Gerenciador de Credenciais do Windows. O aplicativo não a exibe de volta, nem a inclui em backup ou log.'
              : 'Nenhuma chave salva. Ela vai para o Gerenciador de Credenciais do Windows, nunca para o arquivo de configurações.'}
          </span>
        </div>

        <div className="key-actions">
          <button
            type="button"
            className="button"
            disabled={busy !== null || key.trim().length === 0}
            onClick={() =>
              void run(
                'key',
                async () => {
                  const status = await bridge.setLlmKey(key)
                  setKey('')
                  return status
                },
                'Chave salva',
                'Não foi possível salvar a chave.',
              )
            }
            data-testid="save-llm-key"
          >
            {busy === 'key' ? 'Salvando…' : 'Salvar chave'}
          </button>
          {llm.hasKey ? (
            <button
              type="button"
              className="button danger"
              disabled={busy !== null}
              onClick={() =>
                void run(
                  'key',
                  () => bridge.clearLlmKey(),
                  'Chave removida',
                  'Não foi possível remover a chave.',
                )
              }
              data-testid="clear-llm-key"
            >
              Remover chave
            </button>
          ) : null}
        </div>
      </div>

      <label className="privacy-note" htmlFor="llm-trusted">
        <input
          id="llm-trusted"
          type="checkbox"
          checked={llm.trustedMode}
          disabled={busy !== null || (!llm.consentGranted && !llm.trustedMode)}
          onChange={(event) =>
            void run(
              'trusted',
              () => bridge.setTrustedMode(event.target.checked),
              event.target.checked
                ? 'Envio direto ativado para este destino'
                : 'A pré-visualização volta a aparecer',
              'Não foi possível alterar o modo confiável.',
            )
          }
          data-testid="llm-trusted"
        />
        <span>
          <strong>Enviar direto, sem pré-visualizar</strong>
          <br />
          {llm.consentGranted || llm.trustedMode
            ? `Vale só para ${llm.destination}. O destino continua visível durante o envio, e a autorização se desfaz sozinha se você mudar provedor, endereço ou modelo.`
            : 'Disponível depois do primeiro envio autorizado para este destino. Dispensar a pré-visualização é uma decisão sobre um destino específico, e ela vem depois de você ter visto esse destino ao menos uma vez.'}
        </span>
      </label>
    </div>
  )
}

// ---------------------------------------------------------------------------
// CAP-AAT-providers
// ---------------------------------------------------------------------------

const READINESS_WORD: Record<ProviderReadiness, string> = {
  ready: 'pronto',
  degraded: 'parcial',
  not_ready: 'indisponível',
}

function formatBytes(bytes: number): string {
  if (bytes <= 0) return '—'
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`
}

/**
 * Providers: what each one is, whether it is ready, and what can be done about
 * it (AC-AAT-providers-01, -03, -04).
 *
 * The panel reads its own status rather than taking it from the shell snapshot:
 * an install changes it, and the shell has no reason to re-read everything for
 * that.
 */
function ProvidersPanel({
  llm,
  onNotice,
}: {
  llm: LlmStatus
  onNotice: (message: string, tone: Tone) => void
}) {
  const [providers, setProviders] = useState<ProviderDetail[]>([])
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [progress, setProgress] = useState<AssetProgress | null>(null)
  const [tests, setTests] = useState<Record<string, ProviderTestResult>>({})
  const [consenting, setConsenting] = useState<ManagedAsset | null>(null)

  const refresh = useCallback(async () => {
    setLoading(true)
    try {
      setProviders(await bridge.providersDetail())
      setError(null)
    } catch (failure) {
      setError(
        failure instanceof BridgeError
          ? failure.message
          : 'O estado dos providers não pôde ser lido.',
      )
    } finally {
      setLoading(false)
    }
  }, [])

  // Re-read when the destination or the key changes: the LLM row is describing
  // exactly those, and a stale "sem chave" next to a key that was just saved is
  // the app contradicting itself on one screen.
  useEffect(() => {
    void refresh()
  }, [refresh, llm.destination, llm.hasKey])

  // Progress arrives from the download loop itself, so the bar reflects bytes
  // that actually landed rather than a timer pretending they did.
  useEffect(() => {
    let disposed = false
    let unlisten: (() => void) | null = null
    void (async () => {
      const stop = await onAssetProgress((next) => setProgress(next))
      if (disposed) stop()
      else unlisten = stop
    })()
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [])

  const run = async (key: string, action: () => Promise<void>) => {
    setBusy(key)
    try {
      await action()
    } catch (failure) {
      onNotice(
        failure instanceof BridgeError ? failure.message : 'A operação não pôde ser concluída.',
        'error',
      )
    } finally {
      setBusy(null)
      setProgress(null)
      await refresh()
    }
  }

  const test = (provider: ProviderDetail) =>
    void run(`test-${provider.id}`, async () => {
      const result = await bridge.testProvider(provider.id)
      setTests((current) => ({ ...current, [provider.id]: result }))
      onNotice(result.message, result.ok ? 'success' : 'error')
    })

  return (
    <section className="settings-panel" data-testid="providers-panel">
      <h2>Providers</h2>
      <p className="lede">
        O que cada parte do aplicativo usa, onde ela roda e o que ela ocupa nesta
        máquina. Os testes usam sempre uma amostra fixa — nunca o que você copiou nem
        o que está na biblioteca.
      </p>

      {loading ? (
        <p className="hint" role="status">
          Lendo o estado dos providers…
        </p>
      ) : error ? (
        <div className="error-note" role="alert" data-testid="providers-error">
          {error}
          <button type="button" className="button" onClick={() => void refresh()}>
            Tentar de novo
          </button>
        </div>
      ) : (
        <ul className="provider-list">
          {providers.map((provider) => (
            <li
              key={provider.id}
              className="provider-card"
              data-testid={`provider-${provider.id}`}
            >
              <div className="provider-head">
                <strong>{provider.label}</strong>
                {/* A word, not a colour (AC-AAT-experience-02). */}
                <span
                  className={
                    provider.readiness === 'ready'
                      ? 'status-pill ready'
                      : provider.readiness === 'degraded'
                        ? 'status-pill degraded'
                        : 'status-pill'
                  }
                  data-testid={`provider-${provider.id}-readiness`}
                >
                  {READINESS_WORD[provider.readiness]}
                </span>
              </div>
              <p className="lede">{provider.detail}</p>

              <dl className="provider-facts">
                <div>
                  <dt>Destino</dt>
                  <dd data-testid={`provider-${provider.id}-destination`}>
                    {provider.destination}
                  </dd>
                </div>
                <div>
                  <dt>Idioma</dt>
                  <dd>{provider.language}</dd>
                </div>
                <div>
                  <dt>Modelo / voz</dt>
                  <dd data-testid={`provider-${provider.id}-model`}>{provider.model}</dd>
                </div>
                <div>
                  <dt>Ocupa aqui</dt>
                  <dd data-testid={`provider-${provider.id}-size`}>
                    {formatBytes(provider.localBytes)}
                  </dd>
                </div>
              </dl>

              {provider.lastError ? (
                <p className="error-note" data-testid={`provider-${provider.id}-error`}>
                  Última falha: {provider.lastError}
                </p>
              ) : null}

              {provider.testSample ? (
                <div className="sample-block">
                  <span className="field-label">Amostra fixa enviada no teste</span>
                  <p className="sample-text" data-testid={`provider-${provider.id}-sample`}>
                    {provider.testSample}
                  </p>
                </div>
              ) : null}

              <button
                type="button"
                className="button"
                onClick={() => test(provider)}
                disabled={busy !== null}
                data-testid={`provider-${provider.id}-test`}
              >
                {busy === `test-${provider.id}` ? 'Testando…' : 'Testar'}
              </button>

              {tests[provider.id] ? (
                <p
                  className={tests[provider.id]!.ok ? 'result-note' : 'error-note'}
                  role="status"
                  data-testid={`provider-${provider.id}-test-result`}
                >
                  {tests[provider.id]!.message}
                </p>
              ) : null}

              {provider.assets.length > 0 ? (
                <ul className="asset-list">
                  {provider.assets.map((asset) => (
                    <li key={asset.id} className="asset-row" data-testid="asset-row">
                      <div className="asset-facts">
                        <strong>{asset.label}</strong>
                        <span className="hint">
                          {asset.state === 'installed'
                            ? `instalado · ${formatBytes(asset.localBytes)}`
                            : asset.state === 'corrupted'
                              ? 'corrompido · não confere com o manifesto'
                              : `não instalado · ${formatBytes(asset.declaredBytes)} para baixar`}
                        </span>
                        <span className="hint">Licença: {asset.license}</span>
                      </div>
                      <div className="asset-actions">
                        {asset.state === 'missing' ? (
                          <button
                            type="button"
                            className="button primary"
                            onClick={() => setConsenting(asset)}
                            disabled={busy !== null}
                            data-testid={`asset-install-${asset.id}`}
                          >
                            Instalar
                          </button>
                        ) : (
                          <>
                            <button
                              type="button"
                              className="button"
                              onClick={() =>
                                void run(`verify-${asset.id}`, async () => {
                                  const state = await bridge.verifyAsset(asset.id)
                                  onNotice(
                                    state === 'installed'
                                      ? 'O arquivo confere com o manifesto publicado.'
                                      : 'O arquivo não confere com o manifesto. Use Reparar.',
                                    state === 'installed' ? 'success' : 'error',
                                  )
                                })
                              }
                              disabled={busy !== null}
                              data-testid={`asset-verify-${asset.id}`}
                            >
                              Verificar
                            </button>
                            <button
                              type="button"
                              className="button"
                              onClick={() => setConsenting(asset)}
                              disabled={busy !== null}
                              data-testid={`asset-repair-${asset.id}`}
                            >
                              Reparar
                            </button>
                            <button
                              type="button"
                              className="button danger"
                              onClick={() =>
                                void run(`remove-${asset.id}`, async () => {
                                  await bridge.removeAsset(asset.id)
                                  onNotice('Arquivo removido desta máquina.', 'success')
                                })
                              }
                              disabled={busy !== null}
                              data-testid={`asset-remove-${asset.id}`}
                            >
                              Remover
                            </button>
                          </>
                        )}
                      </div>

                      {progress && progress.assetId === asset.id ? (
                        <progress
                          className="asset-progress"
                          value={progress.receivedBytes}
                          max={Math.max(progress.declaredBytes, progress.receivedBytes)}
                          data-testid={`asset-progress-${asset.id}`}
                        >
                          {formatBytes(progress.receivedBytes)} de{' '}
                          {formatBytes(progress.declaredBytes)}
                        </progress>
                      ) : null}
                    </li>
                  ))}
                </ul>
              ) : null}
            </li>
          ))}
        </ul>
      )}

      {consenting ? (
        <AssetConsent
          asset={consenting}
          busy={busy !== null}
          onCancel={() => setConsenting(null)}
          onConfirm={(repair) => {
            const asset = consenting
            setConsenting(null)
            void run(`install-${asset.id}`, async () => {
              await bridge.installAsset(asset.id, true, repair)
              onNotice('Arquivo instalado e verificado pelo checksum.', 'success')
            })
          }}
        />
      ) : null}
    </section>
  )
}

/**
 * Consent before a download (AC-AAT-providers-03).
 *
 * It names the size and the origin, because those are the two facts the user is
 * agreeing to. A dialog that only asks "baixar?" is asking about nothing.
 */
function AssetConsent({
  asset,
  busy,
  onCancel,
  onConfirm,
}: {
  asset: ManagedAsset
  busy: boolean
  onCancel: () => void
  onConfirm: (repair: boolean) => void
}) {
  const repair = asset.state !== 'missing'
  return (
    <div className="modal-backdrop">
      <div
        className="modal"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="asset-consent-title"
        data-testid="asset-consent"
      >
        <div className="modal-content">
          <h2 id="asset-consent-title">
            {repair ? 'Reparar este arquivo?' : 'Baixar este arquivo?'}
          </h2>
          <p className="lede">
            {repair
              ? 'O arquivo atual é apagado e baixado de novo da origem abaixo.'
              : 'O download começa agora, da origem abaixo.'}{' '}
            O conteúdo é conferido pelo checksum publicado antes de ser usado; se não
            conferir, ele é descartado e nada é instalado.
          </p>
          <dl className="provider-facts">
            <div>
              <dt>Arquivo</dt>
              <dd>{asset.label}</dd>
            </div>
            <div>
              <dt>Tamanho</dt>
              <dd data-testid="asset-consent-size">{formatBytes(asset.declaredBytes)}</dd>
            </div>
            <div>
              <dt>Origem</dt>
              <dd className="mono-path" data-testid="asset-consent-origin">
                {asset.origin}
              </dd>
            </div>
            <div>
              <dt>Licença</dt>
              <dd>{asset.license}</dd>
            </div>
          </dl>
        </div>
        <div className="modal-actions">
          <button
            type="button"
            className="button"
            onClick={onCancel}
            disabled={busy}
            data-testid="asset-consent-cancel"
          >
            Agora não
          </button>
          <button
            type="button"
            className="button primary"
            onClick={() => onConfirm(repair)}
            disabled={busy}
            data-testid="asset-consent-accept"
          >
            {repair ? 'Reparar' : 'Baixar'}
          </button>
        </div>
      </div>
    </div>
  )
}
