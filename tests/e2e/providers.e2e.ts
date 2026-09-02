/**
 * CAP-AAT-providers — real Windows binary.
 *
 * The automated block reads the provider surface and drives the consent dialog
 * up to the point where a real download would start. Everything past that point
 * needs the network, a real credential store and a disk that can run out, and is
 * in the manual block.
 *
 * Repository-level evidence lives in `src-tauri/tests/provider_management.rs`.
 */

describe('AudioText providers', () => {
  beforeEach(async () => {
    await (await $('[data-testid="nav-settings"]')).click()
    await expect(await $('[data-testid="providers-panel"]')).toBeDisplayed()
  })

  // AC-AAT-providers-01: every provider states destination, language, model and
  // what it occupies here.
  it('states destination, language, model and local size for each provider', async () => {
    for (const id of ['stt', 'llm', 'tts']) {
      await expect(await $(`[data-testid="provider-${id}-destination"]`)).toBeDisplayed()
      await expect(await $(`[data-testid="provider-${id}-model"]`)).toBeDisplayed()
      await expect(await $(`[data-testid="provider-${id}-size"]`)).toBeDisplayed()
      // Readiness is a word, not a colour.
      const readiness = await (await $(`[data-testid="provider-${id}-readiness"]`)).getText()
      expect(['pronto', 'parcial', 'indisponível']).toContain(readiness.trim())
    }
  })

  // AC-AAT-providers-01: the sample is fixed and visible before the test runs.
  it('shows the fixed sample before it can be sent', async () => {
    const sample = await $('[data-testid="provider-llm-sample"]')
    await expect(sample).toBeDisplayed()
    const text = await sample.getText()
    expect(text).toContain('teste fixo')
  })

  // AC-AAT-providers-03: consent names the size and the origin.
  it('names size, origin and licence before starting a download', async () => {
    const install = await $('[data-testid^="asset-install-"]')
    if (!(await install.isExisting())) return // already installed on this machine

    await install.click()
    const dialog = await $('[data-testid="asset-consent"]')
    await expect(dialog).toBeDisplayed()
    await expect(await $('[data-testid="asset-consent-size"]')).toBeDisplayed()
    await expect(await $('[data-testid="asset-consent-origin"]')).toHaveText(
      expect.stringContaining('https://'),
    )
    await expect(dialog).toHaveText(expect.stringContaining('checksum'))

    // Declining starts nothing.
    await (await $('[data-testid="asset-consent-cancel"]')).click()
    await expect(dialog).not.toBeExisting()
  })

  // AC-AAT-providers-04: with nothing installed, the app guides instead of
  // pretending to be ready.
  it('guides installation instead of claiming readiness', async () => {
    const readiness = await (await $('[data-testid="provider-stt-readiness"]')).getText()
    if (readiness.trim() !== 'indisponível') return

    await expect(await $('[data-testid="provider-stt"]')).toHaveText(
      expect.stringContaining('Instale o transcritor'),
    )
  })
})

/**
 * Manual smoke — CAP-AAT-providers
 * =================================
 *
 *  1. AC-AAT-providers-03 — a real download. With the model missing, press
 *     Instalar, read the size and the origin, accept. The progress bar advances
 *     with real bytes. When it finishes, the row says "instalado" with a size
 *     that matches what Explorer shows in `%APPDATA%\…\models\whisper\`.
 *  2. AC-AAT-providers-03 — a download interrupted. Start an install and pull
 *     the network (or kill the app) halfway. Reopen: the row still says "não
 *     instalado", there is no `.part` left behind, and installing again starts
 *     from zero rather than resuming unknown bytes.
 *  3. AC-AAT-providers-03 — a corrupted asset. With the model installed, open
 *     the `.bin` in a hex editor and change one byte. Press Verificar: it says
 *     the file does not match the manifest. Press Reparar and accept: the file
 *     is removed and downloaded again, and Verificar then passes.
 *  4. AC-AAT-providers-03 — no space. Fill the drive and start an install. It
 *     fails with a message you can act on, no partial file survives, and the
 *     previously installed assets are untouched.
 *  5. AC-AAT-providers-03 — Remover. Press Remover on the model. The file is
 *     gone from `%APPDATA%\…\models\`, the row says "não instalado", and the
 *     capture flow now says the transcriber is missing instead of failing after
 *     the user has already spoken.
 *  6. AC-AAT-providers-02 — the credential lifecycle. Save a key in
 *     Configurações. Open `control /name Microsoft.CredentialManager` →
 *     Credenciais do Windows: there is an AudioText entry. Replace the key and
 *     confirm the entry changed. Revoke it and confirm it is gone. At no point
 *     does the app show the value back.
 *  7. AC-AAT-providers-02 — the key is nowhere else. With a key saved, search
 *     `%APPDATA%\…\settings.json`, `audiotext.sqlite`, the exported `.zip` and
 *     `logs\audiotext.log` for it. It is in none of them.
 *  8. AC-AAT-providers-01 — the test uses the sample. With a proxy or with the
 *     provider's own request log, press Testar for the LLM and read what was
 *     sent: exactly the sample shown on screen. Then put something recognisable
 *     in the clipboard and in the library and press Testar again: neither
 *     appears in the request.
 *  9. AC-AAT-providers-01 — the last error persists. Break the key on purpose
 *     and press Testar. The row keeps "Última falha" visible after the toast is
 *     gone. Fix the key, press Testar again: the failure line disappears.
 * 10. AC-AAT-providers-04 — degradation with everything off. Turn off the
 *     network. The library, the search, the detail, the export and the manual
 *     entry all keep working. Capture still works if the model is installed.
 *     Explicar clipboard fails with a message about the network, and nothing in
 *     the recovery mentions the AIOSON Play.
 */
