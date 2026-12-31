import type { ReactNode } from 'react'

interface Option {
  readonly id: string
  readonly name: ReactNode
  readonly note?: string
}

interface Props {
  readonly label: string
  readonly options: readonly Option[]
  readonly current: string | undefined
  readonly onPick: (id: string) => void
}

export function Options({ label, options, current, onPick }: Props) {
  return (
    <ul className="options" aria-label={label}>
      {options.map(({ id, name, note }) => (
        <li key={id}>
          <button
            type="button"
            aria-pressed={id === current}
            onClick={() => {
              onPick(id)
            }}
          >
            <span>{name}</span>
            {note !== undefined && <small>{note}</small>}
          </button>
        </li>
      ))}
    </ul>
  )
}
