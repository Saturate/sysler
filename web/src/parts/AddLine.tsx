import { type SubmitEvent, useState } from 'react'

const MAX_CHARS = 500

export function AddLine({ label, onAdd }: { readonly label: string; readonly onAdd: (text: string) => void }) {
  const [text, setText] = useState('')
  function add(event: SubmitEvent) {
    event.preventDefault()
    if (text.trim() === '') return
    onAdd(text.trim())
    setText('')
  }
  return (
    <form className="line" onSubmit={add}>
      <input
        className="add"
        aria-label={label}
        placeholder={label}
        maxLength={MAX_CHARS}
        autoComplete="off"
        value={text}
        onChange={({ target }) => {
          setText(target.value)
        }}
      />
      {text.trim() !== '' && (
        <button type="submit" className="button">
          Add
        </button>
      )}
    </form>
  )
}
