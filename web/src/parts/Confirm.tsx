import { Trans } from '@lingui/react/macro'
import { useState } from 'react'

interface Props {
  readonly label: string
  readonly name?: string
  readonly question: string
  readonly onConfirm: () => void
}

export function Confirm({ label, name = label, question, onConfirm }: Props) {
  const [isAsking, setIsAsking] = useState(false)
  const [wasAsked, setWasAsked] = useState(false)
  if (!isAsking) {
    return (
      <button
        type="button"
        className="button"
        aria-label={name}
        autoFocus={wasAsked}
        onClick={() => {
          setIsAsking(true)
          setWasAsked(true)
        }}
      >
        {label}
      </button>
    )
  }
  const answer = label.toLowerCase()
  return (
    <div role="group" aria-label={question} className="confirm">
      <span role="alert">{question}</span>
      <button
        type="button"
        className="button"
        onClick={() => {
          setIsAsking(false)
          onConfirm()
        }}
      >
        <Trans>Yes, {answer}</Trans>
      </button>
      <button
        type="button"
        className="button"
        autoFocus
        onClick={() => {
          setIsAsking(false)
        }}
      >
        <Trans>No</Trans>
      </button>
    </div>
  )
}
