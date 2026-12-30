import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import type { Task } from '../../api/schema'
import { Markdown } from '../../parts/Markdown'
import type { Submit } from '../../parts/TaskRow'
import { useDraft } from '../../parts/useDraft'

const MAX_CHARS = 50_000
const BETWEEN_VERSIONS = '\n\n---\n\n'

interface Draft {
  readonly seen: string
  readonly text: string
  readonly basedOn: readonly string[]
  readonly isMerge: boolean
}

interface Props {
  readonly task: Task
  readonly isDisabled: boolean
  readonly submit: Submit
}

export function NotesField({ task, isDisabled, submit }: Props) {
  const { current, others } = task.notes
  const versions = [current, ...others]
  const count = versions.length
  const everything = versions.flatMap(({ written_by }) => written_by)
  const { draft, change, finish, drop } = useDraft<Draft>(({ seen, text, basedOn, isMerge }) => {
    if (isMerge) {
      submit({ type: 'resolve_notes', task: task.id, resolves: [...basedOn], text })
      return
    }
    const [based_on] = basedOn
    if (text !== seen && based_on !== undefined) submit({ type: 'edit_notes', task: task.id, based_on, text })
  })

  if (draft !== undefined) {
    return (
      <section aria-label={t`Notes`}>
        <h2 className="apart"><Trans>Notes</Trans></h2>
        <textarea
          className="notes"
          aria-label={t`Text of the note`}
          rows={10}
          maxLength={MAX_CHARS}
          autoFocus
          value={draft.text}
          onChange={({ target }) => {
            change({ ...draft, text: target.value })
          }}
        />
        <div className="choice">
          <button type="button" className="button main" onClick={finish}>
            <Trans>Save</Trans>
          </button>
          <button type="button" className="button" onClick={drop}>
            <Trans>Cancel</Trans>
          </button>
        </div>
      </section>
    )
  }

  return (
    <section aria-label={t`Notes`}>
      <h2 className="apart"><Trans>Notes</Trans></h2>
      {others.length === 0 ? (
        <>
          {current.text.trim() !== '' && <Markdown text={current.text} />}
          {!isDisabled && (
            <button
              type="button"
              className="button"
              onClick={() => {
                change({ seen: current.text, text: current.text, basedOn: current.written_by, isMerge: false })
              }}
            >
              {current.text.trim() === '' ? t`Write a note` : t`Edit the note`}
            </button>
          )}
        </>
      ) : (
        <>
          <p><Trans>This note was changed in {count} places at the same time. Nothing is lost: here is each version.</Trans></p>
          {versions.map(({ text, written_by }, position) => {
            const number = position + 1
            return (
            <article key={written_by.join()} className="version" aria-label={t`Version ${number}`}>
              {text.trim() === '' ? <p><Trans>This version is empty.</Trans></p> : <Markdown text={text} />}
              {!isDisabled && (
                <button
                  type="button"
                  className="button"
                  onClick={() => {
                    submit({ type: 'resolve_notes', task: task.id, resolves: everything, text })
                  }}
                >
                  <Trans>Keep only version {number}</Trans>
                </button>
              )}
            </article>
            )
          })}
          {!isDisabled && (
            <button
              type="button"
              className="button main"
              onClick={() => {
                const text = versions.map((version) => version.text).join(BETWEEN_VERSIONS)
                change({ seen: '', text, basedOn: everything, isMerge: true })
              }}
            >
              <Trans>Combine them</Trans>
            </button>
          )}
        </>
      )}
    </section>
  )
}
