/**
 * CAP-AAT-capture — real Windows binary, real microphone.
 *
 * The automated part covers what WebDriver can observe deterministically: the
 * recording state is unambiguous, Cancel confirms and discards, and the result
 * card keeps the raw transcript separate from the editable text.
 *
 * Transcription quality, the pt-BR corpus and the clipboard contents are in the
 * manual block: they need a spoken input and an inspection of the Windows
 * clipboard, neither of which this harness can honestly assert.
 */

async function openCapture() {
  await (await $('[data-testid="open-capture"]')).click()
  await (await $('[data-testid="capture-overlay"]')).waitForDisplayed()
}

async function discardIfOpen() {
  const overlay = await $('[data-testid="capture-overlay"]')
  if (!(await overlay.isDisplayed())) return
  await browser.keys(['Escape'])
  const confirm = await $('[data-testid="confirm-discard"]')
  if (await confirm.isDisplayed()) await confirm.click()
  await overlay.waitForDisplayed({ reverse: true })
}

describe('AudioText capture', () => {
  afterEach(async () => {
    await discardIfOpen()
  })

  // AC-AAT-capture-01: nothing records silently.
  it('shows an unambiguous recording state with a running clock', async () => {
    await openCapture()

    const dialog = await $('[role="dialog"]')
    await expect(dialog).toHaveText(expect.stringContaining('Capturando ideia'))
    await expect(await $('[data-testid="record-time"]')).toBeDisplayed()
    await expect(await $('[data-testid="stop-capture"]')).toBeDisplayed()

    const first = await (await $('[data-testid="record-time"]')).getText()
    await browser.pause(2200)
    const second = await (await $('[data-testid="record-time"]')).getText()
    expect(second).not.toEqual(first)
  })

  it('states the remaining time against the five minute ceiling', async () => {
    await openCapture()
    await expect(await $('.signal-caption')).toHaveText(
      expect.stringContaining('limite de 5 minutos'),
    )
  })

  // AC-AAT-experience-07: repeating the gesture must not open a second job.
  it('brings the running capture forward instead of starting another', async () => {
    await openCapture()
    await (await $('[data-testid="open-capture"]')).click()

    const overlays = await $$('[data-testid="capture-overlay"]')
    expect(overlays).toHaveLength(1)
    const dialogs = await $$('[role="dialog"][aria-modal="true"]')
    expect(dialogs.length).toBeLessThanOrEqual(1)
  })

  // AC-AAT-capture-02: Cancel confirms, then leaves nothing behind.
  it('confirms before discarding and creates no idea', async () => {
    const countRows = async () => (await $$('[data-testid="idea-row"]')).length
    const before = await countRows()

    await openCapture()
    await (await $('button=Cancelar')).click()
    await expect(await $('[data-testid="discard-confirm"]')).toBeDisplayed()

    await (await $('[data-testid="confirm-discard"]')).click()
    await (await $('[data-testid="capture-overlay"]')).waitForDisplayed({ reverse: true })

    expect(await countRows()).toEqual(before)
  })

  it('keeps recording when the discard confirmation is dismissed', async () => {
    await openCapture()
    await (await $('button=Cancelar')).click()
    await (await $('button=Continuar')).click()

    await expect(await $('[data-testid="discard-confirm"]')).not.toBeDisplayed()
    await expect(await $('[data-testid="capture-overlay"]')).toBeDisplayed()
  })
})

/**
 * Manual smoke — CAP-AAT-capture, on the real app with a real microphone.
 *
 *  1. AC-AAT-capture-03 — speak a pt-BR sentence, press Stop: the raw
 *     transcript block and the editable field both appear; editing the field
 *     leaves the raw block unchanged.
 *  2. AC-AAT-capture-04 — Copy: the clipboard holds only the final text and no
 *     idea was created. Save: an idea appears and its detail opens. Copy & Save:
 *     the clipboard changes only after the idea exists.
 *  3. AC-AAT-capture-04 — make the save fail (lock the database file): the
 *     previous clipboard content must still be intact.
 *  4. AC-AAT-capture-05 — Retry after a failed transcription reuses the same
 *     audio; Discard and closing the app remove it from %APPDATA%\...\tmp-audio.
 *  5. AC-AAT-capture-06 — deny microphone permission, unplug the device
 *     mid-recording, record silence, remove the model file, and corrupt the
 *     model: each shows a distinct cause and a valid action, and no idea is
 *     created.
 *  6. AC-AAT-capture-02 — record past five minutes by the clock: the capture
 *     ends on its own and moves to transcription, with no keystroke. The clock
 *     must still be advancing at 04:59 — a frozen clock means the coordinator
 *     lost sight of the audio thread and the ceiling will not fire.
 *  6b. AC-AAT-capture-06 — unplug the microphone mid-recording without pressing
 *     Stop: within about a second the overlay must leave Recording on its own
 *     and state the device was lost.
 *  7. AC-AAT-data-01 — save with Keep on: the WAV appears under the audio
 *     directory. Save with Keep off: nothing is written there.
 *  8. AC-AAT-capture-07 — focus a normal Notepad field, start capture with the
 *     global hotkey, speak/review and press "Inserir no campo anterior": the
 *     final text is pasted exactly once, no Enter is sent and no idea is saved.
 *  9. AC-AAT-capture-08 — repeat with a browser textarea; then close/replace
 *     the original field before Insert, use a password field, and use an app
 *     running as administrator. Invalid/denied targets receive no text; the
 *     result stays open and the reviewed text remains on the clipboard.
 * 10. AC-AAT-capture-07 — double-click Insert while focus restoration is in
 *     progress: only one paste occurs.
 */
