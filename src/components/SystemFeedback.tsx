/**
 * The one place the app talks back (CAP-AAT-experience).
 *
 * Two things it gets right that an inline toast list did not:
 *
 * A failure is announced as an alert and everything else as a status. Screen
 * readers interrupt for the first and wait for the second, which is the whole
 * difference between "your save failed" and "text copied" — and it is not
 * something a single `aria-live="polite"` region can express
 * (AC-AAT-experience-03).
 *
 * And every notice carries a mark and a word, not only a colour: a red toast is
 * invisible to a red-green colour blind user and to anyone with a monitor in
 * night mode (AC-AAT-experience-02).
 */

export type NoticeTone = 'success' | 'error' | 'neutral'

export interface Notice {
  id: number
  message: string
  tone: NoticeTone
}

const TONE: Record<NoticeTone, { mark: string; label: string }> = {
  success: { mark: '✓', label: 'Concluído' },
  error: { mark: '!', label: 'Falha' },
  neutral: { mark: '·', label: 'Aviso' },
}

export interface SystemFeedbackProps {
  notices: Notice[]
}

export function SystemFeedback({ notices }: SystemFeedbackProps) {
  const failures = notices.filter((notice) => notice.tone === 'error')
  const rest = notices.filter((notice) => notice.tone !== 'error')

  return (
    <div className="toast-region" data-testid="system-feedback">
      {/* Failures interrupt. */}
      <div role="alert" aria-live="assertive" aria-atomic="false">
        {failures.map((notice) => (
          <NoticeLine key={notice.id} notice={notice} />
        ))}
      </div>
      {/* Everything else waits its turn. */}
      <div role="status" aria-live="polite" aria-atomic="false">
        {rest.map((notice) => (
          <NoticeLine key={notice.id} notice={notice} />
        ))}
      </div>
    </div>
  )
}

function NoticeLine({ notice }: { notice: Notice }) {
  const tone = TONE[notice.tone]
  return (
    <div className={notice.tone === 'neutral' ? 'toast' : `toast ${notice.tone}`}>
      <span className="toast-mark" aria-hidden="true">
        {tone.mark}
      </span>
      {/* The word is for the reader, the mark is for the eye; both say the same
          thing, so neither has to be the only channel. */}
      <span className="sr-only">{tone.label}: </span>
      <span>{notice.message}</span>
    </div>
  )
}
