/**
 * CAP-AAT-data — real Windows binary.
 *
 * The automated block drives the data panel and the kept-audio controls through
 * WebDriver. The parts that decide whether this capability actually works are in
 * the manual block: they need a second machine's package, a locked file, a
 * killed process and a look at `%APPDATA%` with Explorer.
 *
 * Repository-level evidence lives in `src-tauri/tests/backup_restore.rs` and
 * `src-tauri/tests/data_safety.rs`, against real ZIP files and a real
 * filesystem.
 */

describe('AudioText data and privacy', () => {
  beforeEach(async () => {
    await (await $('[data-testid="nav-settings"]')).click()
    await expect(await $('[data-testid="data-settings"]')).toBeDisplayed()
  })

  // AC-AAT-data-03: the warning is readable before the button is pressed.
  it('warns about the package before offering to write one', async () => {
    const warning = await $('[data-testid="export-warning"]')
    await expect(warning).toHaveText(expect.stringContaining('legível'))
    await expect(warning).toHaveText(expect.stringContaining('Nada é enviado'))
    await expect(await $('[data-testid="exports-dir"]')).toBeDisplayed()
  })

  it('writes a package and names the file it wrote', async () => {
    await (await $('[data-testid="export-run"]')).click()
    const result = await $('[data-testid="export-result"]')
    await result.waitForDisplayed({ timeout: 30_000 })
    await expect(result).toHaveText(expect.stringContaining('.zip'))
  })

  // AC-AAT-data-04: a path that is not a package is refused with a reason that
  // stays on screen.
  it('refuses a path that is not a package and keeps the reason visible', async () => {
    await (await $('[data-testid="restore-path"]')).setValue('C:\\Windows\\notepad.exe')
    await (await $('[data-testid="restore-run"]')).click()

    const failure = await $('[data-testid="restore-error"]')
    await failure.waitForDisplayed({ timeout: 15_000 })
    await expect(failure).toHaveText(expect.stringContaining('Nada foi restaurado'))
  })

  // AC-AAT-data-02: the claim about the log is checkable in the app.
  it('shows the local log so the privacy claim can be checked', async () => {
    await (await $('[data-testid="log-toggle"]')).click()
    const view = await $('[data-testid="log-view"]')
    await view.waitForDisplayed()

    const text = await view.getText()
    // Whatever it contains, it must not contain content.
    expect(text).not.toContain('Ideia')
    expect(text).not.toContain('.wav')
    expect(text).not.toContain('C:\\')
  })
})

/**
 * Manual smoke — CAP-AAT-data
 * ============================
 *
 * Items 1–4 need a voice capture with "Manter áudio" checked. Items 6–9 need a
 * second library, which the easiest way to get is: export, rename
 * `%APPDATA%\com.aioson.audiotext\audiotext.sqlite` while the app is closed,
 * start the app (it creates a fresh library), and restore into it.
 *
 *  1. AC-AAT-data-01 — Keep is opt-in. Capture two ideas: one saved with
 *     "Manter áudio" and one without. Open `%APPDATA%\…\audio\`: there is
 *     exactly one `.wav`, and its name is the id of the first idea. The second
 *     idea's detail says "Descartado após transcrever".
 *  2. AC-AAT-data-06 — playback. Open the kept idea, press "Ouvir o áudio
 *     original". It plays what was said. Pause resumes from the same position;
 *     "Parar e voltar ao início" restarts it. Neither touches the text.
 *  3. AC-AAT-data-06 — dropping just the audio. Press "Apagar só o áudio" and
 *     confirm. The `.wav` is gone from `%APPDATA%\…\audio\`, the idea is still
 *     in the library with its text and its raw transcript, and the detail now
 *     says the audio was discarded.
 *  4. AC-AAT-data-06 — removal under a lock. Capture with Keep again. Open the
 *     `.wav` in a media player that holds the file open, then press "Apagar só o
 *     áudio". The app refuses with a message saying the idea is intact, and the
 *     idea still shows its audio. Close the player and retry: it works.
 *  5. AC-AAT-data-03 — what the package contains. Export, then open the `.zip`
 *     in Explorer. It has exactly `manifest.json`, `library.json` and an
 *     `audio/` folder. Open `library.json` in Notepad: your ideas are readable
 *     there — that is the warning being true. Search it for the API key, the
 *     endpoint, "trustedMode" and your hotkeys: none are present.
 *  6. AC-AAT-data-03 — an empty library is reproduced. With a fresh library,
 *     restore the package. Every idea, its state, its collection, its tags and
 *     its kept audio come back, and the audio plays.
 *  7. AC-AAT-data-04 — restoring twice changes nothing. Restore the same package
 *     again: everything is reported as already here, nothing is duplicated, and
 *     the count in the rail does not move.
 *  8. AC-AAT-data-04 — a divergent id is reported, never overwritten. Edit one
 *     restored idea's text, then restore the package again. That idea is listed
 *     as a conflict and the text you typed is still there.
 *  9. AC-AAT-data-04 — a hostile package. Make a copy of a package and, with any
 *     zip tool, add a file named `..\\..\\fora.txt` to it. Restore it: the app
 *     refuses saying nothing was restored, and no file called `fora.txt` exists
 *     anywhere. Repeat with a `.zip` that is not a package (rename any file) and
 *     with a package whose `manifest.json` says `"version": 99`.
 * 10. AC-AAT-data-04 — no space. Fill the disk (or restore onto a nearly full
 *     drive) and restore a package with audio. The restore fails, the library is
 *     exactly as it was, and no partial `.wav` is left in `%APPDATA%\…\audio\`.
 * 11. AC-AAT-data-05 — crash mid-write. Start a restore of a large package and
 *     kill the process (Task Manager → End task). Reopen the app: the library is
 *     either the previous one or the complete restored one. Never half of it,
 *     and never a row with an audio file that is not there.
 * 12. AC-AAT-data-02 — the log after a full session. Do items 1 through 5, then
 *     open "Ver o registro". Every line is a state, a code and numbers. Then
 *     open `%APPDATA%\…\logs\audiotext.log` in Notepad and search it for the
 *     text of your ideas, for anything you copied, and for the API key: none are
 *     there.
 */
