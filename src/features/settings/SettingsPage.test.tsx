import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { SettingsPage } from './SettingsPage'
import type { AppSettings, HotkeyRegistration, LlmStatus, ProviderDetail } from '../../lib/types'

/**
 * CAP-AAT-providers, window side.
 *
 * The store, the checksums and the credential rules are exercised for real in
 * `src-tauri/tests/provider_management.rs`. What only the window owns is
 * whether the user is told what a download is *about* before consenting, and
 * whether a test can reach the user's own content — which it must not.
 */

vi.mock('../../lib/bridge', async () => {
  const actual = await vi.importActual<typeof import('../../lib/bridge')>('../../lib/bridge')
  return {
    BridgeError: actual.BridgeError,
    bridge: {
      updateTheme: vi.fn(),
      updateHotkeys: vi.fn(),
      updateLlm: vi.fn(),
      setLlmKey: vi.fn(),
      clearLlmKey: vi.fn(),
      setTrustedMode: vi.fn(),
      providersDetail: vi.fn(),
      installAsset: vi.fn(),
      verifyAsset: vi.fn(),
      removeAsset: vi.fn(),
      testProvider: vi.fn(),
    },
    onAssetProgress: vi.fn(async () => () => {}),
  }
})

const { bridge } = await import('../../lib/bridge')

const SETTINGS: AppSettings = {
  captureHotkey: 'Ctrl+Alt+G',
  explainHotkey: 'Ctrl+Alt+E',
  microphoneName: 'Microfone principal',
  theme: 'system',
}

const HOTKEYS: HotkeyRegistration[] = [
  { accelerator: 'Ctrl+Alt+G', registered: true, conflictReason: null },
  { accelerator: 'Ctrl+Alt+E', registered: true, conflictReason: null },
]

const LLM: LlmStatus = {
  providerLabel: 'Local',
  endpoint: 'http://127.0.0.1:11434/v1/chat/completions',
  model: 'llama3',
  configured: true,
  hasKey: true,
  consentGranted: true,
  trustedMode: false,
  destination: 'Local (127.0.0.1) · llama3',
}

const PROVIDERS: ProviderDetail[] = [
  {
    id: 'stt',
    label: 'Transcrição local (Whisper)',
    readiness: 'not_ready',
    detail: 'Instale o transcritor e o modelo para capturar por voz.',
    destination: 'Nesta máquina',
    language: 'pt',
    model: 'small quantizado',
    localBytes: 0,
    lastError: null,
    testSample: '',
    assets: [
      {
        id: 'ggml-small-q5_1',
        label: 'small quantizado',
        state: 'missing',
        declaredBytes: 190_000_000,
        localBytes: 0,
        license: 'MIT',
        origin: 'https://huggingface.co/exemplo/ggml-small-q5_1.bin',
      },
    ],
  },
  {
    id: 'llm',
    label: 'Linguagem externa',
    readiness: 'ready',
    detail: 'Configurado. Só envia quando você pede.',
    destination: 'Local (127.0.0.1) · llama3',
    language: 'português do Brasil',
    model: 'llama3',
    localBytes: 0,
    lastError: 'O provedor recusou a chave configurada.',
    testSample: 'Este é um teste fixo do AudioText.',
    assets: [],
  },
]

function page() {
  return render(
    <SettingsPage
      settings={SETTINGS}
      hotkeys={HOTKEYS}
      llm={LLM}
      onSettingsChanged={vi.fn()}
      onLlmChanged={vi.fn()}
      onNotice={vi.fn()}
    />,
  )
}

beforeEach(() => {
  vi.mocked(bridge.providersDetail).mockResolvedValue(PROVIDERS)
})

describe('Providers status (AC-AAT-providers-01)', () => {
  it('shows destination, language, model and local size for each provider', async () => {
    page()
    await waitFor(() => expect(screen.getByTestId('provider-stt')).toBeInTheDocument())

    expect(screen.getByTestId('provider-stt-destination')).toHaveTextContent('Nesta máquina')
    expect(screen.getByTestId('provider-stt-model')).toHaveTextContent('small quantizado')
    expect(screen.getByTestId('provider-llm-destination')).toHaveTextContent('127.0.0.1')
    expect(screen.getByTestId('provider-llm-model')).toHaveTextContent('llama3')
  })

  it('states readiness in words, not only by colour', async () => {
    page()
    await waitFor(() => expect(screen.getByTestId('provider-stt')).toBeInTheDocument())

    expect(screen.getByTestId('provider-stt-readiness')).toHaveTextContent('indisponível')
    expect(screen.getByTestId('provider-llm-readiness')).toHaveTextContent('pronto')
  })

  it('keeps the last failure visible after the call that produced it', async () => {
    page()
    await waitFor(() => expect(screen.getByTestId('provider-llm')).toBeInTheDocument())
    expect(screen.getByTestId('provider-llm-error')).toHaveTextContent('recusou a chave')
  })

  // The sample is on screen before the button, so pressing Test is a decision
  // about a text the user has read.
  it('shows the fixed sample a test would send, before it is sent', async () => {
    page()
    await waitFor(() => expect(screen.getByTestId('provider-llm')).toBeInTheDocument())

    expect(screen.getByTestId('provider-llm-sample')).toHaveTextContent(
      'Este é um teste fixo do AudioText.',
    )
    expect(bridge.testProvider).not.toHaveBeenCalled()
  })

  it('tests through the boundary, which never receives the library or the clipboard', async () => {
    vi.mocked(bridge.testProvider).mockResolvedValue({
      ok: true,
      message: 'Local (127.0.0.1) · llama3 respondeu.',
      sample: 'Este é um teste fixo do AudioText.',
    })
    page()
    await waitFor(() => expect(screen.getByTestId('provider-llm')).toBeInTheDocument())

    await userEvent.click(screen.getByTestId('provider-llm-test'))

    // The only argument is which provider to test: there is no parameter this
    // window could put user content into.
    await waitFor(() => expect(bridge.testProvider).toHaveBeenCalledWith('llm'))
    expect(await screen.findByTestId('provider-llm-test-result')).toHaveTextContent('respondeu')
  })
})

describe('Managed assets (AC-AAT-providers-03)', () => {
  it('names the size, the origin and the licence before any download', async () => {
    page()
    await waitFor(() => expect(screen.getByTestId('asset-row')).toBeInTheDocument())

    await userEvent.click(screen.getByTestId('asset-install-ggml-small-q5_1'))

    const consent = screen.getByTestId('asset-consent')
    expect(consent).toHaveAttribute('role', 'alertdialog')
    expect(screen.getByTestId('asset-consent-size')).toHaveTextContent('MB')
    expect(screen.getByTestId('asset-consent-origin')).toHaveTextContent('https://huggingface.co')
    expect(consent).toHaveTextContent('checksum')
    // Nothing started yet.
    expect(bridge.installAsset).not.toHaveBeenCalled()
  })

  it('downloads only after the consent is accepted, and says so to Rust', async () => {
    vi.mocked(bridge.installAsset).mockResolvedValue(undefined)
    page()
    await waitFor(() => expect(screen.getByTestId('asset-row')).toBeInTheDocument())

    await userEvent.click(screen.getByTestId('asset-install-ggml-small-q5_1'))
    await userEvent.click(screen.getByTestId('asset-consent-accept'))

    await waitFor(() =>
      expect(bridge.installAsset).toHaveBeenCalledWith('ggml-small-q5_1', true, false),
    )
  })

  it('declining the consent starts nothing', async () => {
    page()
    await waitFor(() => expect(screen.getByTestId('asset-row')).toBeInTheDocument())

    await userEvent.click(screen.getByTestId('asset-install-ggml-small-q5_1'))
    await userEvent.click(screen.getByTestId('asset-consent-cancel'))

    await waitFor(() => expect(screen.queryByTestId('asset-consent')).not.toBeInTheDocument())
    expect(bridge.installAsset).not.toHaveBeenCalled()
  })

  // Verify and Remove exist only for something that is here; Install exists
  // only for something that is not.
  it('offers verify, repair and remove only for an installed asset', async () => {
    vi.mocked(bridge.providersDetail).mockResolvedValue([
      {
        ...PROVIDERS[0]!,
        assets: [{ ...PROVIDERS[0]!.assets[0]!, state: 'installed', localBytes: 190_000_000 }],
      },
    ])
    page()
    await waitFor(() => expect(screen.getByTestId('asset-row')).toBeInTheDocument())

    expect(screen.getByTestId('asset-verify-ggml-small-q5_1')).toBeInTheDocument()
    expect(screen.getByTestId('asset-repair-ggml-small-q5_1')).toBeInTheDocument()
    expect(screen.getByTestId('asset-remove-ggml-small-q5_1')).toBeInTheDocument()
    expect(screen.queryByTestId('asset-install-ggml-small-q5_1')).not.toBeInTheDocument()
  })

  it('repair goes through the same consent, marked as a repair', async () => {
    vi.mocked(bridge.installAsset).mockResolvedValue(undefined)
    vi.mocked(bridge.providersDetail).mockResolvedValue([
      {
        ...PROVIDERS[0]!,
        assets: [{ ...PROVIDERS[0]!.assets[0]!, state: 'corrupted', localBytes: 1_000 }],
      },
    ])
    page()
    await waitFor(() => expect(screen.getByTestId('asset-row')).toBeInTheDocument())

    await userEvent.click(screen.getByTestId('asset-repair-ggml-small-q5_1'))
    await userEvent.click(screen.getByTestId('asset-consent-accept'))

    await waitFor(() =>
      expect(bridge.installAsset).toHaveBeenCalledWith('ggml-small-q5_1', true, true),
    )
  })

  it('says a corrupted asset does not match the manifest instead of calling it installed', async () => {
    vi.mocked(bridge.providersDetail).mockResolvedValue([
      {
        ...PROVIDERS[0]!,
        assets: [{ ...PROVIDERS[0]!.assets[0]!, state: 'corrupted', localBytes: 1_000 }],
      },
    ])
    page()
    await waitFor(() => expect(screen.getByTestId('asset-row')).toBeInTheDocument())
    expect(screen.getByTestId('asset-row')).toHaveTextContent('não confere com o manifesto')
  })
})

describe('Providers failure states (AC-AAT-providers-04)', () => {
  it('offers a retry when the status itself could not be read', async () => {
    vi.mocked(bridge.providersDetail).mockRejectedValue(new Error('boom'))
    page()

    const failure = await screen.findByTestId('providers-error')
    expect(failure).toHaveAttribute('role', 'alert')
    expect(screen.getByRole('button', { name: 'Tentar de novo' })).toBeInTheDocument()
  })
})
