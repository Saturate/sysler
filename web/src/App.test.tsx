// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, it, vi } from 'vitest'
import { connect } from './api/client'
import { App, type Arrival } from './App'
import { type Session, SignInNeeded } from './session/session'

const HERE = 'https://sysler.example.test'
const TODAY = '2026-12-28'

let replies: Readonly<Record<string, Response>> = {}

function answers(byPath: Readonly<Record<string, Response>>) {
  replies = byPath
  vi.stubGlobal('fetch', (request: Request) => {
    const answer = replies[new URL(request.url).pathname]
    return answer === undefined ? Promise.reject(new TypeError('offline')) : Promise.resolve(answer.clone())
  })
}

function show(changes: Partial<Session> = {}, arrival: Arrival = { signedIn: true }) {
  const session: Session = {
    isSignedIn: () => Promise.resolve(true),
    signInAddress: () => Promise.resolve(new URL('https://id.example.test/authorize')),
    finishSignIn: () => Promise.resolve(),
    accessToken: () => Promise.resolve('token'),
    signOut: async (clear) => {
      await clear()
      return { serverTold: true }
    },
    ...changes,
  }
  const clearDevice = vi.fn(() => Promise.resolve())
  const goTo = vi.fn()
  render(
    <App
      api={connect(session, HERE)}
      session={session}
      arrival={arrival}
      zone="Europe/Copenhagen"
      clearDevice={clearDevice}
      goTo={goTo}
    />,
  )
  return { clearDevice, goTo }
}

afterEach(cleanup)

const nothing = { '/v1/projects': Response.json([]), '/v1/people': Response.json([]) }

it('hides what a private event is about and says when a calendar is incomplete', async () => {
  const calendar = { id: 'c', name: 'Work', owner: 'u', shared: true }
  const at = (time: string) => ({ date: TODAY, time })
  const event = { calendar: 'c', starts: at('09:30:00'), ends: at('10:00:00'), is_private: true }
  answers({
    ...nothing,
    '/v1/today': Response.json({
      date: TODAY,
      overdue: [],
      due: [],
      calendar_events: { calendars: [calendar], events: [event], incomplete: ['c'] },
    }),
  })
  show()
  expect(await screen.findByText('Busy')).toBeTruthy()
  expect(screen.getByText('09:30 to 10:00')).toBeTruthy()
  expect(screen.getByText(/Work may be missing events/)).toBeTruthy()
  expect(screen.getByText('Nothing is due today.')).toBeTruthy()
})

it('offers a new try when the server is out of reach', async () => {
  answers({})
  show()
  const again = await screen.findByRole('button', { name: 'Try again' })
  answers({ ...nothing, '/v1/today': Response.json({ date: TODAY, overdue: [], due: [] }) })
  fireEvent.click(again)
  expect(await screen.findByRole('heading', { name: 'Monday 28 December' })).toBeTruthy()
})

it('offers a new sign-in when the old one has run out', async () => {
  const { goTo } = show({ accessToken: () => Promise.reject(new SignInNeeded()) })
  fireEvent.click(await screen.findByRole('button', { name: 'Sign in again' }))
  await vi.waitFor(() => {
    expect(goTo).toHaveBeenCalledOnce()
  })
})

it('says which permission is missing', async () => {
  const refused = Response.json({ error: 'missing_scope', message: 'no' }, { status: 403 })
  answers({ '/v1/today': refused, '/v1/projects': refused, '/v1/people': refused })
  show()
  expect(await screen.findByText(/allow sysler:read/)).toBeTruthy()
})

it('removes everything from the device even when the sign-in server cannot be told', async () => {
  answers({})
  const { clearDevice } = show({
    signOut: async (clear) => {
      await clear()
      return { serverTold: false }
    },
  })
  fireEvent.click(screen.getByRole('button', { name: 'Sign out' }))
  expect(await screen.findByRole('button', { name: 'Sign in' })).toBeTruthy()
  expect(clearDevice).toHaveBeenCalledOnce()
  expect(screen.getByRole('alert').textContent).toContain('could not be told')
})
