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
  readonly maxChars?: number
  readonly onSave: (edit: Edit) => void
}

export function EditableText({ label, value, isDisabled = false, maxChars = MAX_CHARS, onSave }: Props) {
  const { draft, change, finish, drop } = useDraft<Edit>(({ seen, to }) => {
    const text = to.trim()
    if (text !== '' && text !== seen) onSave({ seen, to: text })
  })
  const shown = draft?.to ?? value
  return (
    <div className="growing" data-text={shown}>
      <textarea
        className="text"
        rows={1}
        maxLength={maxChars}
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
    </div>
  )
}
