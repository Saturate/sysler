import { Trans } from '@lingui/react/macro'
import { type SubmitEvent, useState } from 'react'

const MAX_CHARS = 500

interface Props {
  readonly label: string
  readonly autoFocus?: boolean
  readonly onAdd: (text: string) => void
}

export function AddLine({ label, autoFocus = false, onAdd }: Props) {
  const [text, setText] = useState('')
  function add(event: SubmitEvent) {
    event.preventDefault()
    if (text.trim() === '') return
    onAdd(text.trim())
    setText('')
  }
  return (
    <form className="line" data-unsaved={text.trim() === '' ? undefined : true} onSubmit={add}>
      <input
        className="add"
        aria-label={label}
        placeholder={label}
        autoFocus={autoFocus}
        maxLength={MAX_CHARS}
        autoComplete="off"
        value={text}
        onChange={({ target }) => {
          setText(target.value)
        }}
      />
      {text.trim() !== '' && (
        <button type="submit" className="button">
          <Trans>Add</Trans>
        </button>
      )}
    </form>
  )
}
