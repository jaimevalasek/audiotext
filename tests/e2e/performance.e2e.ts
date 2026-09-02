/**
 * CAP-AAT-experience — budgets and responsiveness (AC-AAT-experience-06).
 *
 * The measured half of the budgets lives in `scripts/benchmark-windows.ps1`,
 * which computes p95 from the app's own event log over real usage. What
 * WebDriver adds here is the part a log cannot show: that the window is still
 * responsive *while* it is waiting, and that a wait is cancellable.
 *
 * Overlay opening is timed here because it never reaches the core and therefore
 * never reaches the log.
 */

const OVERLAY_BUDGET_MS = 250

describe('AudioText responsiveness', () => {
  beforeEach(async () => {
    await (await $('[data-testid="nav-library"]')).click()
  })

  // AC-AAT-experience-06: the overlay is the one budget measured in the window.
  it('opens the capture overlay within the declared budget', async () => {
    const samples: number[] = []

    for (let attempt = 0; attempt < 10; attempt += 1) {
      const started = Date.now()
      await (await $('[data-testid="open-capture"]')).click()
      await (await $('[data-testid="capture-overlay"]')).waitForDisplayed({ timeout: 5_000 })
      samples.push(Date.now() - started)

      const cancel = await $('[data-testid="capture-cancel"]')
      if (await cancel.isExisting()) await cancel.click()
      await browser.pause(120)
    }

    samples.sort((a, b) => a - b)
    const p95 = samples[Math.max(0, Math.ceil(samples.length * 0.95) - 1)]!
    console.log(`overlay p95: ${p95} ms (teto ${OVERLAY_BUDGET_MS} ms) — amostras: ${samples}`)
    expect(p95).toBeLessThanOrEqual(OVERLAY_BUDGET_MS)
  })

  // A wait the user cannot leave is worse than a slow wait.
  it('keeps the window responsive and the wait cancellable', async () => {
    await (await $('[data-testid="open-capture"]')).click()
    await (await $('[data-testid="capture-overlay"]')).waitForDisplayed()

    // The window still answers while a flow owns the coordinator.
    const cancel = await $('[data-testid="capture-cancel"]')
    await expect(cancel).toBeEnabled()
    await cancel.click()
    await expect(await $('[data-testid="capture-overlay"]')).not.toBeDisplayed()
  })

  // AC-AAT-experience-07: repeating a gesture brings the job forward, never
  // starts a second one.
  it('does not create a second job when the gesture is repeated', async () => {
    await (await $('[data-testid="open-capture"]')).click()
    await (await $('[data-testid="capture-overlay"]')).waitForDisplayed()

    await (await $('[data-testid="open-capture"]')).click()
    const overlays = await $$('[data-testid="capture-overlay"]')
    expect(overlays.length).toBe(1)

    const cancel = await $('[data-testid="capture-cancel"]')
    if (await cancel.isExisting()) await cancel.click()
  })
})

/**
 * Manual smoke — budgets
 * =======================
 *
 *  1. AC-AAT-experience-06 — the reference profile. Run
 *     `npm run benchmark:windows` and keep the output: the p95 numbers mean
 *     nothing without the machine they were measured on, which the script
 *     records.
 *  2. AC-AAT-experience-06 — 30 warm samples. Capture and transcribe thirty
 *     times, warm (not the first run after a boot), then run the benchmark
 *     again. Below thirty samples the script says the number is indicative.
 *  3. AC-AAT-experience-06 — the overlay by hand. With a stopwatch, press
 *     `Ctrl+Alt+G` ten times from an idle window. The overlay is on screen
 *     within a quarter of a second every time, including the first after the app
 *     has been idle for an hour.
 *  4. AC-AAT-experience-06 — responsiveness under load. Start a transcription of
 *     a five-minute recording. While it runs: scroll the library, open Settings,
 *     type in the search field, press Cancelar. Everything responds and Cancelar
 *     actually stops it.
 *  5. AC-AAT-experience-07 — two accelerators at once. During a capture, press
 *     `Ctrl+Alt+E`. The app reports the running job with guidance instead of
 *     opening a second flow. Repeat in the other direction.
 *  6. AC-AAT-experience-07 — double Save. Press Salvar twice as fast as you can
 *     on a result card. Exactly one idea appears in the library, and with
 *     Copy & Save the clipboard changes exactly once.
 *  7. AC-AAT-experience-06 — a big library. With 500 ideas, open the library and
 *     type in the search field. The list repaints without the window freezing;
 *     the row count is the one Rust returned, not a page of it.
 */
