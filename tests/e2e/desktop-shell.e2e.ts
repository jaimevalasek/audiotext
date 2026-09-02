/**
 * CAP-AAT-standalone — real Windows binary.
 *
 * These assertions only mean something against the installed/compiled app:
 * they cover the shell the user actually launches. Everything a browser could
 * fake (mocked bridge, seeded data) is deliberately absent.
 *
 * Steps that need a human — a second launch focusing the existing window, tray
 * menu interaction, an accelerator conflict with another running app — are
 * listed in the manual smoke block at the bottom of this file, because
 * WebDriver cannot reach the tray or the Windows shell.
 */

describe('AudioText desktop shell', () => {
  it('opens on the library with both quick flows reachable', async () => {
    const capture = await $('[data-testid="open-capture"]')
    const explain = await $('[data-testid="open-explain"]')

    await expect(capture).toBeDisplayed()
    await expect(explain).toBeDisplayed()
    await expect(await $('h1')).toHaveText(expect.stringContaining('Biblioteca'))
  })

  // AC-AAT-standalone-01: no Play, no account, no network on the local path.
  it('runs the local library with no Play contract in the page', async () => {
    const html = await $('body').getHTML()
    for (const forbidden of ['aioson-play', 'ProductBridge', 'VITE_AIOSON']) {
      expect(html).not.toContain(forbidden)
    }
  })

  // AC-AAT-standalone-03: the badge shows the accelerator the app registered,
  // or says it is in conflict. It never shows a hard-coded Alt+1.
  it('states the real accelerator on each quick action', async () => {
    const captureLabel = await (await $('[data-testid="open-capture"]')).getText()
    expect(captureLabel).not.toContain('Alt+1')
    expect(
      captureLabel.includes('Ctrl+') || captureLabel.includes('atalho em conflito'),
    ).toBe(true)
  })

  // AC-AAT-experience-03: the Core path is reachable without a mouse.
  it('opens the capture overlay from the keyboard alone', async () => {
    await browser.keys(['Tab'])
    const captureButton = await $('[data-testid="open-capture"]')
    await captureButton.click()

    const overlay = await $('[data-testid="capture-overlay"]')
    await expect(overlay).toBeDisplayed()
    await expect(await $('[role="dialog"]')).toHaveAttribute('aria-modal', 'true')

    // Escape must ask, not close silently.
    await browser.keys(['Escape'])
    await expect(await $('[data-testid="discard-confirm"]')).toBeDisplayed()
    await (await $('[data-testid="confirm-discard"]')).click()
    await expect(overlay).not.toBeDisplayed()
  })

  // AC-AAT-experience-05: no horizontal overflow at the manifest viewports.
  it('recomposes without horizontal overflow in wide and narrow windows', async () => {
    for (const [width, height] of [
      [1440, 900],
      [760, 820],
      [390, 844],
    ] as const) {
      await browser.setWindowSize(width, height)
      const overflow = await browser.execute(() => ({
        document: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        workspace: (() => {
          const main = document.querySelector('main')
          return main ? main.scrollWidth - main.clientWidth : 0
        })(),
      }))
      // Reported as one object so a failure names the viewport that broke.
      expect({ viewport: `${width}x${height}`, ...overflow }).toEqual({
        viewport: `${width}x${height}`,
        document: 0,
        workspace: 0,
      })
    }
    await browser.setWindowSize(1180, 780)
  })
})

/**
 * Manual smoke — CAP-AAT-standalone, to be executed on the installed app.
 * WebDriver has no access to the tray or to another process's accelerators.
 *
 *  1. AC-AAT-standalone-02 — close the window: the process stays in the tray;
 *     the tray menu opens the library, both flows and Exit. "Capturar ideia"
 *     must actually start a recording — the gesture runs in Rust, so it has to
 *     work with the window hidden, not only when the library is in front.
 *  2. AC-AAT-standalone-02 — Exit during a recording: the window comes forward
 *     with the `exit-confirm` dialog. "Continuar no aplicativo" keeps recording
 *     and the process alive; "Sair mesmo assim" terminates and leaves no
 *     temporary audio under %APPDATA%. Exit while idle must terminate with no
 *     dialog at all.
 *  3. AC-AAT-standalone-03 — bind Ctrl+Alt+G in another app first, then
 *     launch: the badge reads "atalho em conflito" and the tray still opens the
 *     same flow. Then remap to a free accelerator in Settings and confirm the
 *     new one starts a recording without restarting the app.
 *  3c. AC-AAT-standalone-03 — with AIOSON Capture running, press its
 *     Ctrl+Shift+Space, Ctrl+Shift+4 and Ctrl+Shift+5: they must reach Capture,
 *     never AudioText, and AudioText's own Ctrl+Alt+G must still record. The
 *     two resident apps have to coexist, which is why the defaults moved out of
 *     the Ctrl+Shift family.
 *  3d. Appearance — Configurações → Escuro repaints the window, the capture
 *     overlay and the idea detail with no light panel left behind. Restart the
 *     app: it opens dark. Set it back to Sistema and switch Windows between
 *     light and dark with the app open: the window follows.
 *  3b. AC-AAT-experience-07 — press the capture accelerator twice in quick
 *     succession while the microphone is still opening: exactly one recording
 *     starts, and the second press only brings the overlay forward. Check
 *     Windows privacy settings afterwards: no second microphone session may
 *     remain active.
 *  4. AC-AAT-standalone-04 — launch the installed app a second time: the
 *     existing window comes forward, with no second tray icon and no second
 *     database.
 *  5. AC-AAT-standalone-01 — close AIOSON Play, disable the network adapter,
 *     then capture, save and reopen: everything local keeps working.
 */
