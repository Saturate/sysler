import { useEffect, useState } from 'react'
import { type Api, dataOf, RequestRefused } from '../api/client'
import type { Today } from '../api/schema'
import { SignInNeeded } from '../session/session'

export interface Names {
  readonly projects: ReadonlyMap<string, string>
  readonly people: ReadonlyMap<string, string>
}

export type TodayState =
  | { readonly kind: 'loading' }
  | { readonly kind: 'ready'; readonly today: Today; readonly names: Names }
  | { readonly kind: 'signed_out' }
  | { readonly kind: 'not_allowed' }
  | { readonly kind: 'failed' }

async function load(api: Api, zone: string, signal: AbortSignal): Promise<TodayState> {
  try {
    const [today, projects, people] = await Promise.all([
      dataOf(api.GET('/v1/today', { params: { query: { zone } }, signal })),
      dataOf(api.GET('/v1/projects', { signal })),
      dataOf(api.GET('/v1/people', { signal })),
    ])
    return {
      kind: 'ready',
      today,
      names: {
        projects: new Map(projects.map(({ id, name }) => [id, name])),
        people: new Map(people.map(({ id, label }) => [id, label])),
      },
    }
  } catch (error) {
    if (error instanceof SignInNeeded) return { kind: 'signed_out' }
    if (error instanceof RequestRefused && error.code === 'missing_scope') return { kind: 'not_allowed' }
    return { kind: 'failed' }
  }
}

export function useToday(api: Api, zone: string): { readonly state: TodayState; readonly retry: () => void } {
  const [state, setState] = useState<TodayState>({ kind: 'loading' })
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    const leaving = new AbortController()
    void load(api, zone, leaving.signal).then((loaded) => {
      if (!leaving.signal.aborted) setState(loaded)
    })
    return () => {
      leaving.abort()
    }
  }, [api, zone, attempt])

  return {
    state,
    retry: () => {
      setState({ kind: 'loading' })
      setAttempt((count) => count + 1)
    },
  }
}
