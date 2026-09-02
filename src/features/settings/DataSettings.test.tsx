import { describe, expect, it, vi } from 'vitest'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { DataSettings, type DataSettingsProps } from './DataSettings'
import type { ExportOutcome, RestoreOutcome } from '../../lib/types'

/**
 * CAP-AAT-data, window side.
 *
 * The package format, the validation and the conflict rules are exercised for
 * real in `src-tauri/tests/backup_restore.rs`. What only the window owns is
 * whether the user is told the truth before they press the button, and whether
 * a rejected package leaves a message they can act on instead of a toast that
 * has already gone.
 */

const EXPORT: ExportOutcome = {
  path: 'C:\\Users\\ana\\AppData\\Roaming\\AudioText\\exports\\audiotext-20260813-120000.zip',
  counts: { ideas: 12, collections: 2, audio: 3 },
  bytes: 2_400_000,
}

function panel(overrides: Partial<DataSettingsProps> = {}) {
  const props: DataSettingsProps = {
    exportsDir: 'C:\\Users\\ana\\AppData\\Roaming\\AudioText\\exports',
    onExport: vi.fn(async () => EXPORT),
    onRestore: vi.fn(async () => ({
      ideasAdded: 0,
      ideasIdentical: 0,
      conflicts: [],
      collectionsAdded: 0,
      audioRestored: 0,
    })),
    onCopyPath: vi.fn(async () => {}),
    onReadLog: vi.fn(async () => []),
    ...overrides,
  }
  return { props, ...render(<DataSettings {...props} />) }
}

describe('Export (AC-AAT-data-03)', () => {
  // The warning is the requirement, not the button. It must be readable before
  // the click, and it must say both things: readable by anyone, and a copy that
  // later deletions do not reach.
  it('warns that the package is readable and does not follow later deletions', () => {
    panel()
    const warning = screen.getByTestId('export-warning')
    expect(warning).toHaveTextContent(/legível/)
    expect(warning).toHaveTextContent(/apagar uma ideia aqui depois não apaga nada/i)
    expect(warning).toHaveTextContent(/Nada é enviado/)
  })

  it('says which parts of the app never enter the package', () => {
    panel()
    const section = screen.getByTestId('data-settings')
    expect(section).toHaveTextContent(/Chaves/)
    expect(section).toHaveTextContent(/consentimento/)
    expect(section).toHaveTextContent(/modelos baixados/)
  })

  it('names the file it wrote and offers to copy the path', async () => {
    const onCopyPath = vi.fn(async () => {})
    const user = userEvent.setup()
    panel({ onCopyPath })

    await user.click(screen.getByTestId('export-run'))

    const result = await screen.findByTestId('export-result')
    expect(result).toHaveTextContent('12 ideia(s)')
    expect(result).toHaveTextContent('3 áudio(s)')
    expect(result).toHaveTextContent(EXPORT.path)

    await user.click(screen.getByTestId('export-copy-path'))
    expect(onCopyPath).toHaveBeenCalledWith(EXPORT.path)
  })

  it('shows where packages are written before anything is generated', () => {
    panel()
    expect(screen.getByTestId('exports-dir')).toHaveTextContent(
      'AudioText\\exports',
    )
  })
})

describe('Restore (AC-AAT-data-04)', () => {
  it('will not submit without a path', async () => {
    const onRestore = vi.fn(async () => ({
      ideasAdded: 0,
      ideasIdentical: 0,
      conflicts: [],
      collectionsAdded: 0,
      audioRestored: 0,
    }))
    panel({ onRestore })

    expect(screen.getByTestId('restore-run')).toBeDisabled()
    await userEvent.setup().type(screen.getByTestId('restore-path'), '   ')
    expect(screen.getByTestId('restore-run')).toBeDisabled()
    expect(onRestore).not.toHaveBeenCalled()
  })

  it('states that a restore adds and never overwrites', () => {
    panel()
    expect(screen.getByTestId('data-settings')).toHaveTextContent(/nunca é sobrescrita/)
  })

  it('reports what a restore did, including the conflicts it refused to overwrite', async () => {
    const outcome: RestoreOutcome = {
      ideasAdded: 4,
      ideasIdentical: 7,
      conflicts: ['idea-a', 'idea-b'],
      collectionsAdded: 1,
      audioRestored: 2,
    }
    const user = userEvent.setup()
    panel({ onRestore: vi.fn(async () => outcome) })

    await user.type(screen.getByTestId('restore-path'), 'C:\\pacote.zip')
    await user.click(screen.getByTestId('restore-run'))

    const result = await screen.findByTestId('restore-result')
    expect(result).toHaveTextContent('4 ideia(s) adicionada(s)')
    expect(result).toHaveTextContent('7 já estavam aqui')

    const conflicts = screen.getByTestId('restore-conflicts')
    expect(conflicts).toHaveTextContent('Nada foi sobrescrito')
    expect(conflicts).toHaveTextContent('idea-a')
    expect(conflicts).toHaveTextContent('idea-b')
  })

  // A refused package is not a toast: the reason has to stay next to the field
  // the user is going to correct.
  it('keeps a rejected package on screen with the reason', async () => {
    const user = userEvent.setup()
    panel({
      onRestore: vi.fn(async () => {
        throw new Error('O pacote contém um arquivo que não faz parte do formato de backup.')
      }),
    })

    await user.type(screen.getByTestId('restore-path'), 'C:\\hostil.zip')
    await user.click(screen.getByTestId('restore-run'))

    const failure = await screen.findByTestId('restore-error')
    expect(failure).toHaveAttribute('role', 'alert')
    expect(failure).toHaveTextContent('não faz parte do formato de backup')
    expect(screen.queryByTestId('restore-result')).not.toBeInTheDocument()
  })
})

describe('Local log (AC-AAT-data-02)', () => {
  it('claims only states and numbers, and shows the log so the claim can be checked', async () => {
    const onReadLog = vi.fn(async () => [
      '2026-08-13T12:00:02+00:00 idea_persisted ok items=1',
      '2026-08-13T12:00:00+00:00 capture_started ok',
    ])
    const user = userEvent.setup()
    panel({ onReadLog })

    expect(screen.getByTestId('data-settings')).toHaveTextContent(
      /estados, códigos, durações e\s+tamanhos/,
    )

    // Not read until asked for: the panel does not open a file to render a
    // paragraph about privacy.
    expect(onReadLog).not.toHaveBeenCalled()

    await user.click(screen.getByTestId('log-toggle'))
    await waitFor(() => expect(onReadLog).toHaveBeenCalledWith(50))

    const view = await screen.findByTestId('log-view')
    expect(view).toHaveTextContent('idea_persisted ok items=1')
    expect(view).toHaveTextContent('capture_started ok')
  })

  it('says the log is empty rather than showing an empty box', async () => {
    const user = userEvent.setup()
    panel({ onReadLog: vi.fn(async () => []) })

    await user.click(screen.getByTestId('log-toggle'))
    expect(await screen.findByTestId('log-view')).toHaveTextContent('Nada registrado ainda')
  })

  it('reports its own expanded state for assistive technology', async () => {
    const user = userEvent.setup()
    panel()

    const toggle = screen.getByTestId('log-toggle')
    expect(toggle).toHaveAttribute('aria-expanded', 'false')
    await user.click(toggle)
    expect(toggle).toHaveAttribute('aria-expanded', 'true')
  })
})
