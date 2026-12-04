import { useEffect, useState } from 'react'
import { onFileDrag } from '../../lib/bridge'

interface FileDropHintProps {
  /** A quick flow already owns the coordinator, so Rust will refuse the drop. */
  busy: boolean
}

/**
 * The window's answer while a file is dragged over it.
 *
 * Purely visual. Rust takes the drop from the native event and opens the
 * capture flow at Transcribing, so this layer never sees a path and never
 * decides what happens to the file.
 */
export function FileDropHint({ busy }: FileDropHintProps) {
  const [dragging, setDragging] = useState(false)

  useEffect(() => {
    let disposed = false
    let unlisten: (() => void) | undefined

    void onFileDrag(setDragging).then((stop) => {
      if (disposed) stop()
      else unlisten = stop
    })

    return () => {
      disposed = true
      unlisten?.()
    }
  }, [])

  if (!dragging) return null

  return (
    <div className="overlay-layer file-drop-hint" data-testid="file-drop-hint">
      <div className={busy ? 'file-drop-card busy' : 'file-drop-card'} role="status">
        {busy ? (
          <>
            <strong>Um fluxo já está aberto</strong>
            <span>Conclua ou feche a captura atual antes de soltar um arquivo.</span>
          </>
        ) : (
          <>
            <strong>Solte para transcrever</strong>
            <span>WAV, MP3, M4A, MP4, AAC, FLAC ou OGG · até 30 min</span>
            <span>O áudio é processado só nesta máquina.</span>
          </>
        )}
      </div>
    </div>
  )
}
