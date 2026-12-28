import { useLayoutEffect, useRef } from 'react'
import { useDraft } from './useDraft'

const MAX_CHARS = 500

interface Edit {
  readonly seen: string
  readonly to: string
}

interface Props {
  readonly label: string
  readonly value: string
  readonly isDisabled?: boolean
  readonly onSave: (edit: Edit) => void
}

export function EditableText({ label, value, isDisabled = false, onSave }: Props) {
  const { draft, change, finish, drop } = useDraft<Edit>(({ seen, to }) => {
    const text = to.trim()
    if (text !== '' && text !== seen) onSave({ seen, to: text })
  })
  const box = useRef<HTMLTextAreaElement>(null)
  const shown = draft?.to ?? value
  useLayoutEffect(() => {
    if (box.current === null) return
    box.current.style.height = 'auto'
    box.current.style.height = `${box.current.scrollHeight}px`
  }, [shown])
  return (
    <textarea
      ref={box}
      className="text"
      rows={1}
      maxLength={MAX_CHARS}
      aria-label={label}
      value={shown}
      disabled={isDisabled}
      onChange={({ target }) => {
        change({ seen: draft?.seen ?? value, to: target.value.replaceAll('\n', ' ') })
      }}
      onBlur={finish}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing) return
        if (event.key === 'Escape') drop()
        if (event.key !== 'Enter') return
        event.preventDefault()
        event.currentTarget.blur()
      }}
    />
  )
}
