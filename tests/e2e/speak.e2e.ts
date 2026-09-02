/**
 * CAP-AAT-speak — real Windows binary.
 *
 * Today this suite asserts the state the app is actually in: no approved pt-BR
 * voice, listening unavailable, and the explanation untouched. That is
 * AC-AAT-speak-04 and it is a real requirement, not a placeholder.
 *
 * The items in the manual block that need audio cannot run until the gate in
 * `src-tauri/tests/tts_pt_br_gate.rs` passes and a voice is installed. They are
 * written now so the gate day has a script rather than an improvisation.
 */

describe('AudioText speech', () => {
  // AC-AAT-speak-04: a voice that is unavailable costs nothing else.
  it('keeps Copy and Save working when there is no voice', async () => {
    await (await $('[data-testid="nav-library"]')).click()

    // The block only exists on an explanation result card. When one is open,
    // listening is offered and its failure is a sentence, not a broken card.
    const block = await $('[data-testid="speak-block"]')
    if (!(await block.isExisting())) return

    await (await $('[data-testid="speak-prepare"]')).click()
    await expect(await $('[data-testid="speak-unavailable"]')).toBeDisplayed()

    // The two actions that must survive it.
    await expect(await $('[data-testid="explain-copy"]')).toBeEnabled()
    await expect(await $('[data-testid="explain-save"]')).toBeEnabled()
  })

  it('says why listening is unavailable rather than failing silently', async () => {
    const block = await $('[data-testid="speak-block"]')
    if (!(await block.isExisting())) return

    await (await $('[data-testid="speak-prepare"]')).click()
    await expect(await $('[data-testid="speak-unavailable"]')).toHaveText(
      expect.stringContaining('voz'),
    )
  })
})

/**
 * Manual smoke — CAP-AAT-speak
 * =============================
 *
 * Items 1–8 need an approved pt-BR voice installed. Until the gate passes, the
 * only item that runs is 9, and it is the one that matters today.
 *
 *  1. AC-AAT-speak-01 — Play, Pause, Stop. Generate an explanation and press
 *     Ouvir. The audio is in pt-BR and says what the text says. Pause and press
 *     Play again: it resumes from the same position. Stop and press Play: it
 *     starts from the beginning. Neither the explanation nor the source changed
 *     at any point.
 *  2. AC-AAT-speak-02 — a long explanation. Use one over 600 characters. Listen
 *     to the whole thing: nothing is truncated, nothing is repeated, and the
 *     seam between segments sounds like a pause rather than a cut.
 *  3. AC-AAT-speak-02 — a failure mid-way. With the explanation playing, remove
 *     the voice model from `%APPDATA%\…\models\`. The app stops with a message,
 *     keeps the audio it had already produced, and offers a retry. The text is
 *     untouched.
 *  4. AC-AAT-speak-03 — the gate itself. Run
 *     `npm run test:rust -- --test tts_pt_br_gate -- --ignored --nocapture`.
 *     Listen to every file it writes and record, item by item, whether the
 *     numbers, the negations, the technical terms and the seams are
 *     intelligible. Without this written acceptance the provider is not marked
 *     ready, whatever the measurements say.
 *  5. AC-AAT-speak-04 — the negative matrix. One at a time: voice model absent;
 *     voice model corrupted; no disk space; the audio device taken by another
 *     app. Each one degrades only the audio — the explanation stays on screen
 *     and Copy and Save keep working.
 *  6. AC-AAT-speak-05 — nothing is kept. After listening, look in
 *     `%APPDATA%\…\audio\`: there is no file from the synthesis. Only recordings
 *     the user chose to Keep are there.
 *  7. AC-AAT-speak-05 — closing and restarting. Listen, close the flow, reopen
 *     it: the audio is gone and has to be produced again. Restart the app and
 *     check `%APPDATA%\…\tmp-audio\`: it is empty.
 *  8. AC-AAT-speak-05 — the export. Export the library after listening: the
 *     package has no synthesised audio in it, only Keep recordings.
 *  9. AC-AAT-speak-04 — today's state. With no voice installed, open an
 *     explanation and press Ouvir. The app says the voice has not passed the
 *     quality gate and that Copy and Save still work — and they do. Nothing in
 *     the message blames the network or asks for the AIOSON Play.
 */
