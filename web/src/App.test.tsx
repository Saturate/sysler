// @vitest-environment happy-dom
import 'fake-indexeddb/auto'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { connect } from './api/client'
import type { Action } from './api/schema'
import { App } from './App'
import { Device } from './device/device'
import { Household } from './device/household'
import { PretendServer } from './device/pretendServer'
import { loadRulesFromDisk } from './rules/story'
import { type Session, SignInNeeded } from './session/session'

const HERE = 'https://sysler.example.test'
const ZONE = 'Europe/Copenhagen'
const today = new Intl.DateTimeFormat('sv-SE', { timeZone: ZONE }).format(new Date())
const project = crypto.randomUUID()
const task = crypto.randomUUID()

let server: PretendServer
let isConnected: boolean
let todayAnswer: object
let household: Household | undefined
let phones = 0

beforeAll(() => {
  loadRulesFromDisk()
  const locks = { request: (_: string, work: () => Promise<unknown>) => work() }
  Object.defineProperty(navigator, 'locks', { configurable: true, value: locks })
})

beforeEach(async () => {
  location.hash = ''
  localStorage.clear()
  server = new PretendServer({ id: crypto.randomUUID(), kind: 'person', label: 'Allan' })
  isConnected = true
  todayAnswer = {}
  vi.stubGlobal('fetch', async (request: Request) => {
    if (!isConnected) throw new TypeError('offline')
    return new URL(request.url).pathname === '/v1/today' ? Response.json(todayAnswer) : server.answer(request)
  })
  const setUp: Action[] = [
    { type: 'create_project', project, name: 'Hjemmet' },
    { type: 'create_task', project, task, title: 'Bins <b>now</b>' },
    {
      type: 'set_due',
      task,
      applies_to: 'this_occurrence',
      due: { seen: null, to: { date: today, time: '08:00:00', zone: ZONE } },
    },
  ]
  for (const action of setUp) await sendToServer(action)
})

afterEach(() => {
  cleanup()
  household?.stop()
  household = undefined
})

async function sendToServer(action: Action): Promise<void> {
  const body = JSON.stringify({ id: crypto.randomUUID(), action })
  await server.answer(new Request(`${HERE}/v1/actions`, { method: 'POST', body }))
}

async function show(changes: Partial<Session> = {}) {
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
  const goTo = vi.fn<(address: URL) => void>()
  const api = connect(session, HERE)
  phones += 1
  household = new Household(api, await Device.open(() => undefined, `app-${phones}`))
  render(
    <App api={api} session={session} household={household} zone={ZONE} clearDevice={clearDevice} goTo={goTo} />,
  )
  return { clearDevice, goTo }
}

async function openSettings() {
  location.hash = '#/settings'
  dispatchEvent(new HashChangeEvent('hashchange'))
  await screen.findByRole('heading', { name: 'Settings' })
}

it('shows what is due, as text and never as HTML', async () => {
  await show()
  expect(await screen.findByText('Bins <b>now</b>')).toBeTruthy()
  expect(screen.getByText('08:00')).toBeTruthy()
  expect(screen.getByText('Hjemmet')).toBeTruthy()
})

it('completes a task without a connection and says it is not sent yet', async () => {
  await show()
  const box = await screen.findByRole('checkbox', { name: /Bins/ })
  isConnected = false
  fireEvent.click(box)
  await vi.waitFor(() => {
    expect(box.getAttribute('aria-checked')).toBe('true')
  })
  expect(await screen.findByText('Offline. 1 change not sent yet.')).toBeTruthy()
})

it('warns before signing out loses a change', async () => {
  const { clearDevice } = await show()
  const box = await screen.findByRole('checkbox', { name: /Bins/ })
  isConnected = false
  fireEvent.click(box)
  await screen.findByText('Offline. 1 change not sent yet.')
  await openSettings()
  fireEvent.click(screen.getByRole('button', { name: 'Sign out' }))
  expect(clearDevice).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole('button', { name: 'Sign out and lose them' }))
  expect(await screen.findByRole('button', { name: 'Sign in' })).toBeTruthy()
  expect(clearDevice).toHaveBeenCalledOnce()
})

it('explains a change the server did not make', async () => {
  await show()
  const box = await screen.findByRole('checkbox', { name: /Bins/ })
  await sendToServer({ type: 'delete_task', task })
  fireEvent.click(box)
  expect(await screen.findByText(/Bins.* was not made: the task is in the trash/)).toBeTruthy()
  fireEvent.click(screen.getByRole('button', { name: 'OK' }))
  await vi.waitFor(() => {
    expect(screen.queryByText(/was not made/)).toBeNull()
  })
})

it('hides what a private event is about and says when a calendar is incomplete', async () => {
  const calendar = { id: 'c', name: 'Work', owner: 'u', shared: true }
  const at = (time: string) => ({ date: today, time })
  const event = { calendar: 'c', starts: at('09:30:00'), ends: at('10:00:00'), is_private: true }
  todayAnswer = { calendar_events: { calendars: [calendar], events: [event], incomplete: ['c'] } }
  await show()
  expect(await screen.findByText('Busy')).toBeTruthy()
  expect(screen.getByText('09:30')).toBeTruthy()
  expect(screen.getByText(/until 10:00, Work/)).toBeTruthy()
  expect(screen.getByText(/Work may be missing events/)).toBeTruthy()
})

it('offers a new sign-in when the old one has run out', async () => {
  const { goTo } = await show({ accessToken: () => Promise.reject(new SignInNeeded()) })
  fireEvent.click(await screen.findByRole('button', { name: 'Sign in again' }))
  await vi.waitFor(() => {
    expect(goTo).toHaveBeenCalledOnce()
  })
})

it('says which permissions are missing', async () => {
  vi.stubGlobal('fetch', () =>
    Promise.resolve(Response.json({ error: 'missing_scope', message: 'no' }, { status: 403 })),
  )
  await show()
  expect(await screen.findByText(/allow sysler:read/)).toBeTruthy()
})

it('says when the sign-in server could not be told about signing out', async () => {
  await show({
    signOut: async (clear) => {
      await clear()
      return { serverTold: false }
    },
  })
  await openSettings()
  fireEvent.click(screen.getByRole('button', { name: 'Sign out' }))
  expect((await screen.findByRole('alert')).textContent).toContain('could not be told')
})

it('keeps the chosen theme on this device, and follows the device until light or dark is chosen', async () => {
  await show()
  const app = document.querySelector('.app')
  expect(app?.getAttribute('data-theme')).toBe('freesia')
  await openSettings()
  fireEvent.click(screen.getByRole('radio', { name: 'Clementine' }))
  fireEvent.click(screen.getByRole('radio', { name: 'Dark' }))
  expect(app?.getAttribute('data-theme')).toBe('clementine')
  expect(app?.getAttribute('data-mode')).toBe('dark')
  expect(localStorage.getItem('sysler-look')).toBe('clementine dark')
})
