import { describe, expect, it, vi } from 'vitest'
import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { AudioPlayer } from './AudioPlayer'

/**
 * CAP-AAT-speak, window side.
 *
 * The state that matters today is the one the app is actually in: no approved
 * pt-BR voice, so listening is unavailable and everything else about the
 * explanation is untouched (AC-AAT-speak-04). The segmentation this would drive
 * is proven in `src-tauri/tests/tts_playback.rs`.
 */

describe('AudioPlayer', () => {
  it('asks Rust to prepare only when the user asks to listen', async () => {
    const onPrepare = vi.fn(async () => ({ segments: [], voice: '' }))
    render(<AudioPlayer onPrepare={onPrepare} />)

    expect(onPrepare).not.toHaveBeenCalled()
    await userEvent.click(screen.getByTestId('speak-prepare'))
    expect(onPrepare).toHaveBeenCalledOnce()
  })

  // The failure has to be readable and has to be the boundary's own sentence:
  // "não foi possível" tells the user nothing they can act on.
  it('states why listening is unavailable instead of failing silently', async () => {
    render(
      <AudioPlayer
        onPrepare={vi.fn(async () => {
          throw new Error(
            'A voz pt-BR ainda não passou pelo gate de qualidade e por isso não está instalada. A explicação continua disponível para copiar e salvar.',
          )
        })}
      />,
    )

    await userEvent.click(screen.getByTestId('speak-prepare'))

    const message = await screen.findByTestId('speak-unavailable')
    expect(message).toHaveAttribute('role', 'status')
    expect(message).toHaveTextContent('gate de qualidade')
    expect(message).toHaveTextContent('copiar e salvar')
  })

  // No transport is drawn while nothing can be played. A Play button that
  // cannot play is a promise the app does not keep.
  it('does not offer a transport it cannot drive', async () => {
    render(
      <AudioPlayer
        onPrepare={vi.fn(async () => {
          throw new Error('Nenhuma voz pt-BR aprovada está instalada.')
        })}
      />,
    )
    await userEvent.click(screen.getByTestId('speak-prepare'))
    await screen.findByTestId('speak-unavailable')

    expect(screen.queryByRole('button', { name: /Reproduzir|Pausar|Parar/ })).not.toBeInTheDocument()
  })

  it('reports what it would speak once a voice exists', async () => {
    render(
      <AudioPlayer
        onPrepare={vi.fn(async () => ({
          voice: 'Kokoro pt-BR (pf_dora)',
          segments: [
            { index: 0, text: 'Primeiro trecho.' },
            { index: 1, text: 'Segundo trecho.' },
          ],
        }))}
      />,
    )

    await userEvent.click(screen.getByTestId('speak-prepare'))

    const ready = await screen.findByTestId('speak-ready')
    expect(ready).toHaveTextContent('Kokoro pt-BR (pf_dora)')
    expect(ready).toHaveTextContent('2 trechos')
  })
})
