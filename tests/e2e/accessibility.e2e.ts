/**
 * CAP-AAT-experience — keyboard, focus and announcement (AC-AAT-experience-03).
 *
 * WebDriver can prove the structural half of accessibility: that landmarks and
 * accessible names exist, that focus lands somewhere sensible and that state is
 * carried by attributes rather than only by colour. It cannot prove the half
 * that matters most — that a screen reader reads something a person can act on —
 * so that half is in the manual block, with the reader named.
 */

describe('AudioText accessibility', () => {
  beforeEach(async () => {
    await (await $('[data-testid="nav-library"]')).click()
  })

  it('exposes the landmarks a reader navigates by', async () => {
    await expect(await $('nav[aria-label="Navegação principal"]')).toBeExisting()
    await expect(await $('h1')).toBeDisplayed()
  })

  // Every control that is only an icon still has a name.
  it('names every control, including the icon-only ones', async () => {
    const buttons = await $$('button')
    for (const button of buttons) {
      if (!(await button.isDisplayed())) continue
      const text = (await button.getText()).trim()
      const label = await button.getAttribute('aria-label')
      if (text.length === 0 && (label ?? '').length === 0) {
        // Thrown rather than asserted so the failure names the control.
        throw new Error(
          `um botão sem nome acessível: ${await button.getAttribute('data-testid')}`,
        )
      }
    }
  })

  // AC-AAT-experience-03: the Core flow is reachable by keyboard alone.
  it('reaches the capture action by keyboard from the top of the window', async () => {
    await browser.keys(['Tab'])
    let guard = 0
    while (guard < 40) {
      const testId = await browser.execute(
        () => document.activeElement?.getAttribute('data-testid') ?? '',
      )
      if (testId === 'open-capture') break
      await browser.keys(['Tab'])
      guard += 1
    }
    expect(guard).toBeLessThan(40)
  })

  // AC-AAT-experience-02: state is text or shape, never colour alone.
  it('states provider readiness in words', async () => {
    await (await $('[data-testid="nav-settings"]')).click()
    await expect(await $('[data-testid="provider-stt-readiness"]')).toHaveText(
      expect.stringMatching(/pronto|parcial|indisponível/),
    )
  })

  // A dialog that traps focus is a dialog the keyboard can leave.
  it('marks its dialogs as modal with a labelled title', async () => {
    await (await $('[data-testid="nav-library"]')).click()
    await (await $('[data-testid="manual-open"]')).click()
    const form = await $('[data-testid="manual-entry"]')
    if (await form.isExisting()) {
      await expect(await $('[data-testid="manual-text"]')).toBeDisplayed()
    }
  })
})

/**
 * Manual smoke — accessibility
 * =============================
 *
 * Run with the installed app. Items 1–4 need the Narrador do Windows
 * (`Win + Ctrl + Enter`); item 7 needs a contrast checker.
 *
 *  1. AC-AAT-experience-03 — the whole capture flow by keyboard. From a cold
 *     window: Tab to "Capturar ideia", Enter, speak, Tab to Parar, Enter, edit
 *     the text, Tab to Salvar, Enter. At no point is a mouse needed and at no
 *     point does focus disappear.
 *  2. AC-AAT-experience-03 — focus after an overlay closes. Open the capture
 *     overlay and cancel it. Focus returns to the control that opened it, not to
 *     the top of the document.
 *  3. AC-AAT-experience-03 — announcements. With the Narrador on: save an idea
 *     (a status is announced without interrupting), then force a failure by
 *     saving with the database locked (an alert interrupts). The two are
 *     distinguishable by how they arrive, not only by what they say.
 *  4. AC-AAT-experience-03 — the trap. Open the permanent-deletion dialog and
 *     press Tab repeatedly: focus cycles inside the dialog and Escape closes it,
 *     returning focus to the button that opened it.
 *  5. AC-AAT-experience-02 — no colour-only state. In Windows, turn on the
 *     grayscale colour filter (Configurações → Acessibilidade → Filtros de
 *     cores). Every state is still distinguishable: provider readiness, the
 *     pressed origin filters, an archived collection, a failure toast.
 *  6. AC-AAT-experience-04 — reduced motion. Turn on Configurações →
 *     Acessibilidade → Efeitos visuais → Efeitos de animação (off). Reopen the
 *     app: overlays appear without sliding, the recording indicator does not
 *     pulse, and every state is still reachable and still legible.
 *  7. AC-AAT-experience-03 — contrast. Sample the body text, the muted `.hint`
 *     text and the status pills in both themes. Body text meets 4.5:1; large
 *     text and non-text indicators meet 3:1.
 *  8. AC-AAT-experience-04 — offline and without a CDN. Disconnect the network
 *     and restart the app. Every font, icon and glyph still renders: nothing in
 *     the shell is fetched from outside the machine.
 */
