import { useState } from 'react'

const FRESH_MS = 1500
const PETALS = [0, 1, 2, 3, 4, 5]

interface Props {
  readonly label: string
  readonly isDone: boolean
  readonly doneAt?: string | undefined
  readonly isDisabled?: boolean
  readonly onChange: (isDone: boolean) => void
}

export function Tick({ label, isDone, doneAt, isDisabled = false, onChange }: Props) {
  const [isFresh, setIsFresh] = useState(() => doneAt !== undefined && Date.now() - Date.parse(doneAt) < FRESH_MS)
  return (
    <button
      type="button"
      role="checkbox"
      className={isFresh && isDone ? 'tick fresh' : 'tick'}
      aria-checked={isDone}
      aria-label={label}
      disabled={isDisabled}
      onClick={() => {
        setIsFresh(!isDone)
        onChange(!isDone)
      }}
    >
      <svg className="check" viewBox="0 0 12 12" aria-hidden="true">
        <path d="M2 6.4 5 9.2 10 3" />
      </svg>
      <svg className="flower" viewBox="-13 -13 26 26" aria-hidden="true">
        <circle className="ring" r="9.5" fill="none" stroke="currentColor" strokeWidth="1.4" />
        {PETALS.map((petal) => (
          <g key={petal} transform={`rotate(${petal * 60})`}>
            <path className={`petal petal-${petal}`} d="M0 0C-6-4-4.5-11 0-12.5C4.5-11 6-4 0 0Z" />
          </g>
        ))}
        <circle className="eye" r="2.2" />
      </svg>
    </button>
  )
}
