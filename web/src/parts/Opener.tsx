import { Trans } from '@lingui/react/macro'
import { type ReactNode, useEffect, useRef, useState } from 'react'

const MARGIN_PX = 16
const UNSAVED = '[data-unsaved]'

interface Props {
  readonly label: string
  readonly name?: string | undefined
  readonly className: string
  readonly face: ReactNode
  readonly children: (close: () => void) => ReactNode
}

export function Opener({ label, name, className, face, children }: Props) {
  const [isOpen, setIsOpen] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const panel = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!isOpen) return undefined
    const opener = button.current
    panel.current?.focus()
    const top = panel.current?.getBoundingClientRect().top ?? 0
    panel.current?.style.setProperty('--space', `${innerHeight - top - MARGIN_PX}px`)
    const leave = ({ target }: Event) => {
      const isOutside = target instanceof Node && root.current?.contains(target) === false
      if (isOutside && panel.current?.querySelector(UNSAVED) == null) setIsOpen(false)
    }
    const escape = ({ key }: KeyboardEvent) => {
      const { activeElement } = document
      const isElsewhere = activeElement !== document.body && root.current?.contains(activeElement) === false
      if (key === 'Escape' && !isElsewhere) setIsOpen(false)
    }
    document.addEventListener('pointerdown', leave)
    document.addEventListener('focusin', leave)
    document.addEventListener('keydown', escape)
    return () => {
      document.removeEventListener('pointerdown', leave)
      document.removeEventListener('focusin', leave)
      document.removeEventListener('keydown', escape)
      if (document.activeElement === document.body) opener?.focus()
    }
  }, [isOpen])

  function close() {
    setIsOpen(false)
  }

  return (
    <div ref={root} className="opener">
      <button
        ref={button}
        type="button"
        className={className}
        aria-label={name}
        aria-haspopup="dialog"
        aria-expanded={isOpen}
        onMouseDown={(event) => {
          event.preventDefault()
        }}
        onClick={() => {
          setIsOpen(!isOpen)
        }}
      >
        {face}
      </button>
      {isOpen && (
        <>
          <div
            className="veil"
            onClick={() => {
              if (panel.current?.querySelector(UNSAVED) == null) close()
            }}
          />
          <div ref={panel} className="panel" role="dialog" aria-label={label} tabIndex={-1}>
            {children(close)}
            <button type="button" className="close" onClick={close}>
              <Trans>Close</Trans>
            </button>
          </div>
        </>
      )}
    </div>
  )
}
