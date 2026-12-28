import { useState } from 'react'

export interface Selection {
  readonly isOn: boolean
  readonly ids: ReadonlySet<string>
  readonly start: () => void
  readonly stop: () => void
  readonly toggle: (id: string) => void
}

const NONE: ReadonlySet<string> = new Set()

export const NOTHING_TO_SELECT: Selection = {
  isOn: false,
  ids: NONE,
  start: () => undefined,
  stop: () => undefined,
  toggle: () => undefined,
}

export function useSelection(): Selection {
  const [ids, setIds] = useState<ReadonlySet<string>>()
  return {
    isOn: ids !== undefined,
    ids: ids ?? NONE,
    start: () => {
      setIds(NONE)
    },
    stop: () => {
      setIds(undefined)
    },
    toggle: (id) => {
      setIds((before) => {
        const after = new Set(before)
        if (!after.delete(id)) after.add(id)
        return after
      })
    },
  }
}
