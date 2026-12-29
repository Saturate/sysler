import { useEffect, useState } from 'react'
import type { EventList } from '../api/schema'
import type { Household, HouseholdState } from '../device/household'

const READ_AGAIN_MS = 5 * 60_000

interface Read {
  readonly from: string
  readonly to: string
  readonly list: EventList | undefined
}

export interface ShownEvents {
  readonly list: EventList | undefined
  readonly isInTrouble: boolean
}

export function useEvents(household: Household, state: HouseholdState, from: string, to: string): ShownEvents {
  const [read, setRead] = useState<Read>()
  const isSaved = household.hasSavedEvents(from, to)
  const isSignedIn = state.me !== undefined
  useEffect(() => {
    if (isSaved || !isSignedIn) return undefined
    let isGone = false
    const look = () => {
      void household.eventsBetween(from, to).then((list) => {
        if (!isGone) setRead((last) => ({ from, to, list: list ?? (last?.from === from ? last.list : undefined) }))
      })
    }
    look()
    const every = setInterval(look, READ_AGAIN_MS)
    return () => {
      isGone = true
      clearInterval(every)
    }
  }, [household, from, to, isSaved, isSignedIn])
  if (isSaved) return { list: state.events?.list, isInTrouble: state.isCalendarInTrouble }
  const isForThese = read?.from === from && read.to === to
  return { list: (isForThese ? read.list : undefined) ?? state.events?.list, isInTrouble: isForThese && read.list === undefined }
}
