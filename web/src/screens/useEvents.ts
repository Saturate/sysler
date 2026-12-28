import { useEffect, useState } from 'react'
import { type Api, dataOf } from '../api/client'
import type { EventList } from '../api/schema'

export type Events =
  | { readonly kind: 'loading' }
  | { readonly kind: 'ready'; readonly list: EventList | undefined }
  | { readonly kind: 'failed' }

export function useEvents(api: Api, day: string, zone: string, isOnline: boolean): Events {
  const [events, setEvents] = useState<Events>({ kind: 'loading' })
  useEffect(() => {
    if (!isOnline) return
    const leaving = new AbortController()
    const { signal } = leaving
    dataOf(api.GET('/v1/today', { params: { query: { zone, date: day } }, signal })).then(
      ({ calendar_events }) => {
        if (!signal.aborted) setEvents({ kind: 'ready', list: calendar_events ?? undefined })
      },
      () => {
        if (!signal.aborted) setEvents({ kind: 'failed' })
      },
    )
    return () => {
      leaving.abort()
    }
  }, [api, day, zone, isOnline])
  return events
}
