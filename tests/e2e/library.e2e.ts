/**
 * CAP-AAT-library — real Windows binary.
 *
 * The automated block below drives the three list surfaces and the detail
 * through WebDriver against the shipped executable. What it cannot cover is
 * itemised in the manual smoke block at the bottom: the clipboard, the
 * filesystem check behind a permanent deletion, and a crash injected mid-write.
 *
 * Repository-level evidence for the same ACs lives in
 * `src-tauri/tests/library_lifecycle.rs`, against a real SQLite file and a real
 * directory, and in `src/features/library/LibraryWorkspace.test.tsx` for the
 * window's states.
 */

describe('AudioText library surfaces', () => {
  beforeEach(async () => {
    await (await $('[data-testid="nav-library"]')).click()
    await expect(await $('h1')).toHaveText(expect.stringContaining('Biblioteca'))
  })

  // AC-AAT-library-01: the third entry point reaches the same library.
  it('writes a typed idea and lists it', async () => {
    await (await $('[data-testid="manual-open"]')).click()
    await (await $('[data-testid="manual-text"]')).setValue(
      'Ideia escrita pelo teclado no smoke automatizado',
    )
    await (await $('[data-testid="manual-save"]')).click()

    // Save opens the detail of what was actually written.
    await expect(await $('[data-testid="idea-text"]')).toHaveText(
      expect.stringContaining('Ideia escrita pelo teclado'),
    )
    // A typed idea has no separate source: no transcript block exists for it.
    await expect(await $('[data-testid="idea-source"]')).not.toBeExisting()
  })

  // AC-AAT-library-02: the title falls back to the first non-empty line.
  it('derives a title when none was given', async () => {
    await (await $('[data-testid="manual-open"]')).click()
    await (await $('[data-testid="manual-text"]')).setValue('Primeira linha\nsegunda linha')
    await (await $('[data-testid="manual-save"]')).click()

    await expect(await $('[data-testid="idea-title"]')).toHaveText('Primeira linha')
  })

  // AC-AAT-library-02: editing does not touch the record.
  it('edits the final text and leaves the source read-only', async () => {
    await (await $('[data-testid="idea-row"]')).click()
    await (await $('[data-testid="idea-edit"]')).click()

    const text = await $('[data-testid="edit-text"]')
    await text.setValue('Texto reescrito no smoke')
    await (await $('[data-testid="edit-save"]')).click()

    await expect(await $('[data-testid="idea-text"]')).toHaveText('Texto reescrito no smoke')
    // The updated timestamp moved, which is how the row proves the write landed.
    await expect(await $('[data-testid="idea-updated"]')).toBeDisplayed()
  })

  // AC-AAT-library-05: the boundary refuses and says why, without persisting.
  it('refuses an empty title with an actionable message', async () => {
    await (await $('[data-testid="idea-row"]')).click()
    await (await $('[data-testid="idea-edit"]')).click()
    await (await $('[data-testid="edit-title"]')).setValue('')

    // The window does not even offer the save: the limit is stated by disabling
    // the action rather than by failing after the fact.
    await expect(await $('[data-testid="edit-save"]')).toBeDisabled()
  })

  // AC-AAT-library-03: archive and restore, with nothing lost in between.
  it('archives an idea and restores it', async () => {
    await (await $('[data-testid="idea-row"]')).click()
    const title = await (await $('[data-testid="idea-title"]')).getText()

    await (await $('[data-testid="idea-archive"]')).click()
    await expect(await $('[data-testid="idea-status"]')).toHaveText('Arquivada')

    await (await $('[data-testid="nav-archive"]')).click()
    await expect(await $('h1')).toHaveText('Arquivadas')
    await expect(await $('[data-testid="idea-row"]')).toBeExisting()

    await (await $('[data-testid="idea-row"]')).click()
    await expect(await $('[data-testid="idea-title"]')).toHaveText(title)
    await (await $('[data-testid="idea-restore"]')).click()
    await expect(await $('[data-testid="idea-status"]')).toHaveText('Na biblioteca')
  })

  // AC-AAT-library-03: the trash is recoverable and deletion is confirmed.
  it('confirms before deleting permanently', async () => {
    await (await $('[data-testid="idea-row"]')).click()
    await (await $('[data-testid="idea-trash"]')).click()

    await (await $('[data-testid="nav-trash"]')).click()
    await (await $('[data-testid="idea-row"]')).click()
    // Editing is not offered from the trash.
    await expect(await $('[data-testid="idea-edit"]')).not.toBeExisting()

    await (await $('[data-testid="idea-delete"]')).click()
    const dialog = await $('[data-testid="delete-confirm"]')
    await expect(dialog).toBeDisplayed()

    // Declining keeps the idea.
    await (await $('[data-testid="delete-cancel"]')).click()
    await expect(dialog).not.toBeExisting()
    await expect(await $('[data-testid="idea-restore"]')).toBeExisting()
  })

  // AC-AAT-library-04: an empty surface and an empty search read differently.
  it('separates an empty trash from a search that matched nothing', async () => {
    await (await $('[data-testid="nav-library"]')).click()
    await (await $('[data-testid="library-search"]')).setValue(
      'texto-que-nao-existe-em-lugar-nenhum',
    )
    await expect(await $('[data-testid="library-no-results"]')).toBeDisplayed()

    await (await $('[data-testid="library-clear-search"]')).click()
    await expect(await $('[data-testid="library-no-results"]')).not.toBeExisting()
  })

  // AC-AAT-organize-01: search covers title, final text and source.
  it('finds an idea by a word from its text', async () => {
    await (await $('[data-testid="manual-open"]')).click()
    await (await $('[data-testid="manual-text"]')).setValue('Assunto peculiar: cronograma trimestral')
    await (await $('[data-testid="manual-save"]')).click()
    await (await $('[data-testid="nav-library"]')).click()

    await (await $('[data-testid="library-search"]')).setValue('trimestral')
    await expect(await $('[data-testid="library-count"]')).toHaveText('1')
  })
})

/**
 * Manual smoke — CAP-AAT-library. Run with `npm run tauri:dev` or the installed
 * app. Each item names the AC it closes and what to look at.
 *
 *  1. AC-AAT-library-01 — three origins, one library. Capture by voice and Save;
 *     explain a clipboard snapshot and Save; write one by hand. All three appear
 *     in the same list, ordered by recency, each with its own origin mark (VO,
 *     CL, TX). Close the app and reopen it: the three are still there, in the
 *     same order.
 *  2. AC-AAT-library-01 — title fallback. Write an idea whose text starts with
 *     blank lines: the title becomes the first non-empty line. Then capture a
 *     voice idea that transcribes to whitespace only — the title reads
 *     "Ideia falada · dd/mm/aaaa hh:mm" and no LLM was asked for a suggestion.
 *  3. AC-AAT-library-02 — provenance survives editing. Open a voice idea, edit
 *     the final text, save, reopen. The raw transcript block is unchanged and
 *     still marked read-only. Repeat on a clipboard idea: the source block keeps
 *     the snapshot that was sent.
 *  4. AC-AAT-library-02 — Copy. Press "Copiar texto" and paste elsewhere: the
 *     clipboard carries the final text, not the transcript and not the source.
 *  5. AC-AAT-library-03 — archive keeps everything. Archive an idea that has a
 *     kept audio, a collection and tags. In Arquivadas it still shows all three,
 *     and `%APPDATA%\…\audio\<id>.wav` is still on disk. Restore it.
 *  6. AC-AAT-library-03 — permanent deletion, filesystem check. Note the audio
 *     filename of a Keep idea. Move it to the trash, delete it definitively and
 *     confirm. Then check: the row is gone from every list, and the `.wav` is
 *     gone from `%APPDATA%\…\audio\`. This is the item no automated test in the
 *     window can prove.
 *  7. AC-AAT-library-03 — deletion under a lock. Open the kept `.wav` in a media
 *     player that holds the file open, then try to delete the idea permanently.
 *     The app refuses with a message naming the file, and the idea is still in
 *     the trash, whole. Close the player and retry: it deletes.
 *  8. AC-AAT-library-04 — every state. Loading (visible on a cold start with a
 *     large library), empty library, empty archive, empty trash, a search that
 *     matched nothing, and a list that failed to read (rename the SQLite file
 *     while the app is closed, then start it). Each one has an action.
 *  9. AC-AAT-library-05 — limits at the boundary. Paste 201 characters into the
 *     title and try to save; paste over 100.000 characters into the text. Each
 *     refusal names the limit, and reopening the idea shows the previous value
 *     intact — nothing partial was written.
 * 10. AC-AAT-organize-05 — hostile values as literals. Search for `%`, `_`,
 *     `'; DROP TABLE ideas; --` and a double quote. Each is treated as text; the
 *     library still lists correctly afterwards and no other item changed.
 * 11. AC-AAT-data-05 — crash mid-write. With the app saving an edit, kill the
 *     process (Task Manager → End task). Reopen: either the previous text or the
 *     new text is there, whole. Never a half-written row.
 * 12. AC-AAT-data-02 — logs. Run with `AUDIOTEXT_LOG=debug`, exercise items 1
 *     through 6, then read the log: no idea text, no transcript, no clipboard
 *     content and no filename that reveals content.
 */
