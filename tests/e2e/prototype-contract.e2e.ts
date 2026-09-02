/**
 * CAP-AAT-experience — prototype fidelity (AC-AAT-experience-01).
 *
 * The prototype manifest lists 41 binding interactions. `aioson
 * prototype:check --strict` proves the *contract* names them; this suite proves
 * the shipped window still has the controls behind them, which is the half a
 * document check cannot do.
 *
 * It asserts reachability, not pixels. A screenshot comparison would fail on a
 * font hint and pass on a missing button; what the AC protects is that no Core
 * action disappeared and that the four recorded deviations are the only ones.
 */

/** The controls each binding interaction is reachable through. */
const SURFACES = [
  {
    route: 'library',
    controls: [
      'open-capture',
      'open-explain',
      'library-search',
      'library-filters',
      'filter-origin-voice',
      'filter-collection',
      'filter-tag',
      'manual-open',
    ],
  },
  { route: 'archive', controls: ['library-search'] },
  { route: 'trash', controls: ['library-search'] },
  { route: 'collections', controls: ['collection-name', 'collection-create'] },
  {
    route: 'settings',
    controls: ['theme-dark', 'save-hotkeys', 'providers-panel', 'data-settings', 'export-run'],
  },
] as const

describe('AudioText prototype contract', () => {
  for (const surface of SURFACES) {
    it(`keeps every binding control on ${surface.route}`, async () => {
      await (await $(`[data-testid="nav-${surface.route}"]`)).click()

      for (const control of surface.controls) {
        const element = await $(`[data-testid="${control}"]`)
        await expect(element).toBeExisting()
      }
    })
  }

  // The five navigation destinations of the manifest, all reachable.
  it('reaches every surface from the rail', async () => {
    for (const route of ['library', 'archive', 'trash', 'collections', 'settings']) {
      await (await $(`[data-testid="nav-${route}"]`)).click()
      await expect(await $('h1')).toBeDisplayed()
    }
  })

  // AC-AAT-experience-05: no surface scrolls the window sideways.
  it('never produces horizontal overflow on any surface', async () => {
    for (const width of [1440, 1100, 900]) {
      await browser.setWindowSize(width, 900)
      for (const route of ['library', 'collections', 'settings']) {
        await (await $(`[data-testid="nav-${route}"]`)).click()
        const overflows = await browser.execute(
          () => document.documentElement.scrollWidth > document.documentElement.clientWidth + 1,
        )
        if (overflows) {
          // Thrown rather than asserted so the failure names the surface and
          // the width, which is the whole of what makes it reproducible.
          throw new Error(`overflow horizontal em ${route} a ${width}px`)
        }
      }
    }
    await browser.setWindowSize(1440, 900)
  })
})

/**
 * Manual smoke — fidelity
 * ========================
 *
 *  1. AC-AAT-experience-01 — the 41 interactions. With the prototype open side
 *     by side, walk the manifest list. Each interaction exists in the app and
 *     leads where the prototype said it would. Note any that does not: that is
 *     the finding.
 *  2. AC-AAT-experience-01 — the recorded deviations, and only those. Confirm
 *     each deviation the PRD records is present and that nothing else differs in
 *     hierarchy, provenance or the direction of the visual language.
 *  3. AC-AAT-experience-01 — `sttLanguage`. The prototype has a transcription
 *     language control; the product does not, deliberately. Confirm it is absent
 *     and that nothing else references it.
 *  4. AC-AAT-experience-02 — every state, by text. Reach in turn: recording,
 *     transcribing, generating, saving, loading, empty, error, permission
 *     denied, cancelled, success. Each is distinguishable with the monitor in
 *     grayscale.
 *  5. AC-AAT-experience-05 — real resize. Drag the window from full width down
 *     to its minimum, slowly. Nothing overflows sideways, no Core action goes
 *     off screen, and overlays recompose without covering the field being typed
 *     in.
 *  6. AC-AAT-experience-05 — two monitors, different DPI. Drag the window from a
 *     100% display to a 150% one. The layout rescales and the titlebar controls
 *     stay where they should.
 *  7. AC-AAT-experience-01 — both themes. Repeat items 4 and 5 in light and in
 *     dark. The light theme is byte-identical to the prototype's palette; the
 *     dark theme keeps the same hierarchy.
 */
