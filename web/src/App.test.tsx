// @vitest-environment happy-dom
import 'fake-indexeddb/auto'
import { i18n } from '@lingui/core'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { connect } from './api/client'
import type { Action } from './api/schema'
import { App } from './App'
import { Device } from './device/device'
import { Household } from './device/household'
import { PretendPushBrowser, PretendReminderServer } from './device/pretendPush'
import { PretendServer } from './device/pretendServer'
import { ReminderChannels } from './device/reminderChannels'
import { forgetLanguage, personalLanguage, pickLanguage } from './look/language'
import { forgetLook, personalTheme } from './look/look'
import { loadRulesFromDisk } from './rules/story'
import { type Session, SignInNeeded } from './session/session'

const HERE = 'https://sysler.example.test'
const ZONE = 'Europe/Copenhagen'
const today = new Intl.DateTimeFormat('sv-SE', { timeZone: ZONE }).format(new Date())
const project = crypto.randomUUID()
const task = crypto.randomUUID()

let server: PretendServer
let reminderServer: PretendReminderServer
let browser: PretendPushBrowser
let isConnected: boolean
let maySaveTheme: boolean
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
  forgetLook()
  forgetLanguage()
  i18n.loadAndActivate({ locale: 'en', messages: {} })
  server = new PretendServer({ id: crypto.randomUUID(), kind: 'person', label: 'Allan', picture: null })
  reminderServer = new PretendReminderServer()
  browser = new PretendPushBrowser()
  isConnected = true
  maySaveTheme = true
  vi.stubGlobal('fetch', async (request: Request) => {
    if (!isConnected) throw new TypeError('offline')
    if (!maySaveTheme && request.method === 'PATCH') {
      return Response.json({ error: 'missing_scope', message: 'no' }, { status: 403 })
    }
    return (await reminderServer.answer(request)) ?? server.answer(request)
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
  household = new Household(api, await Device.open(() => undefined, `app-${phones}`), ZONE, { theme: personalTheme, language: personalLanguage })
  render(
    <App
      session={session}
      household={household}
      reminders={new ReminderChannels(api, browser)}
      zone={ZONE}
      clearDevice={clearDevice}
      goTo={goTo}
    />,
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
  expect(screen.getByRole('listitem').textContent).toContain('Hjemmet')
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
  server.events = { calendars: [calendar], events: [event], incomplete: ['c'] }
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

const shownTheme = () => document.querySelector('.app')?.getAttribute('data-theme')

it('light or dark follows the device until chosen, and stays on this device', async () => {
  await show()
  await openSettings()
  fireEvent.click(screen.getByRole('radio', { name: 'Dark' }))
  expect(document.querySelector('.app')?.getAttribute('data-mode')).toBe('dark')
  expect(localStorage.getItem('sysler-look')).toBe('default dark icons')
})

it('shows the default of the installation until the person picks a theme, which the server keeps', async () => {
  await show()
  expect(shownTheme()).toBe('freesia')
  await openSettings()
  fireEvent.click(screen.getByRole('radio', { name: 'Clementine' }))
  expect(shownTheme()).toBe('clementine')
  await vi.waitFor(() => {
    expect(server.theme).toBe('clementine')
  })
})

it('a person picks the name others see, and hears when it was not saved', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  await openSettings()
  const field = () => screen.getByRole('textbox', { name: 'Your name' })
  const type = (name: string) => {
    fireEvent.change(field(), { target: { value: name } })
    fireEvent.blur(field())
  }
  type('Tine')
  await vi.waitFor(() => {
    expect(server.me.label).toBe('Tine')
    expect(field()).toHaveProperty('value', 'Tine')
  })
  isConnected = false
  type('Tina')
  await screen.findByText(/Your name was not saved/)
  expect(server.me.label).toBe('Tine')
})

it('uses the theme the person picked on another device', async () => {
  server.theme = 'clementine'
  await show()
  await vi.waitFor(() => {
    expect(shownTheme()).toBe('clementine')
  })
})

it('the first device a person uses decides their language, so reminders have one too', async () => {
  await show()
  await vi.waitFor(() => {
    expect(server.language).toBe('en')
  })
})

it('uses the language the person picked on another device', async () => {
  server.language = 'da'
  await show()
  expect(await screen.findByRole('heading', { name: 'I dag' })).toBeDefined()
  expect(document.documentElement.lang).toBe('da')
  expect(server.language).toBe('da')
})

it('changes language at once, and keeps it for the next device', async () => {
  await show()
  await openSettings()
  fireEvent.click(screen.getByRole('radio', { name: 'Dansk' }))
  expect(await screen.findByRole('heading', { name: 'Indstillinger' })).toBeDefined()
  await vi.waitFor(() => {
    expect(server.language).toBe('da')
  })
})

it('a theme picked without a connection stays, and is sent later', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  await openSettings()
  isConnected = false
  fireEvent.click(screen.getByRole('radio', { name: 'Clementine' }))
  await household?.exchange()
  expect(shownTheme()).toBe('clementine')
  expect(server.theme).toBeNull()
  isConnected = true
  await household?.exchange()
  expect(server.theme).toBe('clementine')
  expect(shownTheme()).toBe('clementine')
})

it('a theme the person may not save does not keep their tasks from arriving', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  await openSettings()
  maySaveTheme = false
  fireEvent.click(screen.getByRole('radio', { name: 'Clementine' }))
  await household?.exchange()
  expect(household?.current().link).toBe('up_to_date')
  await vi.waitFor(() => {
    expect(shownTheme()).toBe('freesia')
  })
})

it('a theme that was not sent never becomes that of the next person', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  isConnected = false
  await openSettings()
  fireEvent.click(screen.getByRole('radio', { name: 'Clementine' }))
  await household?.exchange()
  server = new PretendServer({ id: crypto.randomUUID(), kind: 'person', label: 'Partner', picture: null })
  isConnected = true
  await household?.exchange()
  expect(server.theme).toBeNull()
  expect(shownTheme()).toBe('freesia')
})

function type(label: string, value: string): HTMLElement {
  const field = screen.getByLabelText(label)
  fireEvent.change(field, { target: { value } })
  return field
}

async function openTask() {
  await screen.findByRole('checkbox', { name: /Bins/ })
  location.hash = `#/task/${task}`
  dispatchEvent(new HashChangeEvent('hashchange'))
  await screen.findByRole('textbox', { name: 'Title' })
}

function openFact(name: 'Due' | 'Repeat' | 'Reminder' | 'Who' | 'Project' | 'Priority' | 'Labels') {
  fireEvent.click(screen.getByRole('button', { name: new RegExp(`^${name} `) }))
}

const onServer = (id = task) => server.visible().tasks.find((one) => one.id === id)

it('shows what quick add understood before saving, and undoes all of it', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  type('Add a task', 'water plants every monday at 18 !high #garden')
  expect(screen.getByText(/at 18:00, every Monday, high priority, new label garden/)).toBeTruthy()
  expect(server.visible().tasks).toHaveLength(1)
  fireEvent.click(screen.getByRole('button', { name: 'Add' }))
  await vi.waitFor(() => {
    expect(server.visible().tasks).toHaveLength(2)
  })
  const added = server.visible().tasks.find(({ title }) => title === 'water plants')
  expect(added).toMatchObject({ priority: 'high', due: { time: '18:00:00' }, repeat: { rule: { every: 1 } } })
  expect(added?.labels).toHaveLength(1)

  fireEvent.click(await screen.findByRole('button', { name: 'Undo' }))
  await vi.waitFor(() => {
    expect(server.visible().tasks).toHaveLength(1)
  })
})

it('lets a pressed button win over what quick add read, and forgets it for the next task', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  type('Add a task', 'paint the fence tomorrow at 18 !high')
  fireEvent.click(screen.getByRole('button', { name: /^Due: Tomorrow 18:00/ }))
  fireEvent.click(screen.getByRole('button', { name: /^Next week/ }))
  fireEvent.click(screen.getByRole('button', { name: 'High' }))
  fireEvent.click(screen.getByRole('button', { name: 'Low' }))
  fireEvent.click(screen.getByRole('button', { name: 'Who' }))
  fireEvent.click(screen.getByRole('checkbox', { name: 'You' }))
  fireEvent.click(screen.getByRole('button', { name: 'Add' }))
  const added = (title: string) => server.visible().tasks.find((one) => one.title === title)
  await vi.waitFor(() => {
    expect(added('paint the fence')).toMatchObject({ priority: 'low', assignees: [server.me.id], due: { time: '18:00:00' } })
  })
  expect(new Date(added('paint the fence')?.due?.date ?? '').getUTCDay()).toBe(1)

  type('Add a task', 'mop the floor')
  fireEvent.click(screen.getByRole('button', { name: 'Add' }))
  await vi.waitFor(() => {
    expect(added('mop the floor')).toMatchObject({ priority: 'normal', assignees: [] })
  })
})

it('moves only the first time of a repeating task when another day is picked', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  type('Add a task', 'water plants every monday at 18')
  fireEvent.click(screen.getByRole('button', { name: /^Due: / }))
  const day = '2031-01-01'
  type('Due date', '')
  expect(screen.getByLabelText('Due time')).toHaveProperty('value', '18:00')
  type('Due date', day)
  fireEvent.click(screen.getByRole('button', { name: 'Add' }))
  await vi.waitFor(() => {
    const added = server.visible().tasks.find((one) => one.title === 'water plants')
    expect(added?.due).toMatchObject({ date: day, time: '18:00:00' })
    expect(added?.repeat?.rule).toMatchObject({ from: 'due', cadence: { type: 'weekly' } })
    expect(new Date(added?.repeat?.scheduled.date ?? '').getUTCDay()).toBe(1)
  })
})

it('forgets the pressed buttons when the text is erased', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  type('Add a task', 'paint the fence')
  fireEvent.click(screen.getByRole('button', { name: 'Who' }))
  fireEvent.click(screen.getByRole('checkbox', { name: 'You' }))
  expect(screen.getByRole('button', { name: /^Who: / })).toBeTruthy()
  type('Add a task', '')
  type('Add a task', 'mop the floor')
  expect(screen.getByRole('button', { name: 'Who' })).toBeTruthy()
})

it('adds a task without a repeat when its date is taken away', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  type('Add a task', 'water plants every monday')
  fireEvent.click(screen.getByRole('button', { name: /^Due: / }))
  fireEvent.click(screen.getByRole('button', { name: 'No date' }))
  fireEvent.click(screen.getByRole('button', { name: 'Add' }))
  await vi.waitFor(() => {
    expect(server.visible().tasks.find((one) => one.title === 'water plants')).toMatchObject({ due: null, repeat: null })
  })
})

it('a task added on Today without a date is due today, so it does not disappear', async () => {
  await show()
  await screen.findByRole('checkbox', { name: /Bins/ })
  type('Add a task', 'mop the floor !high')
  fireEvent.click(screen.getByRole('button', { name: 'Add' }))
  expect(await screen.findByRole('checkbox', { name: 'mop the floor' })).toBeTruthy()

  type('Add a task', 'read the book Friday Night')
  fireEvent.click(screen.getByRole('checkbox', { name: 'Use the text as written' }))
  fireEvent.click(screen.getByRole('button', { name: 'Add' }))
  expect(await screen.findByRole('checkbox', { name: 'read the book Friday Night' })).toBeTruthy()
})

it('asks whether a new date is for this one or for all later ones when the task repeats', async () => {
  await sendToServer({
    type: 'set_repeat',
    task,
    repeat: { seen: null, to: { from: 'due', every: 1, cadence: { type: 'daily' } } },
  })
  await show()
  await openTask()
  openFact('Due')
  type('Due time', '10:30')
  expect(screen.queryByRole('button', { name: 'Save' })).toBeNull()
  fireEvent.click(screen.getByRole('button', { name: 'Only this one' }))
  await vi.waitFor(() => {
    expect(onServer()?.due?.time).toBe('10:30:00')
  })
  expect(onServer()?.repeat?.scheduled.time).toBe('08:00:00')

  openFact('Due')
  type('Due time', '11:00')
  fireEvent.click(screen.getByRole('button', { name: 'This and all later ones' }))
  await vi.waitFor(() => {
    expect(onServer()?.repeat?.scheduled.time).toBe('11:00:00')
  })
})

it('changes everything about a task from its own page', async () => {
  await show()
  await openTask()
  fireEvent.blur(type('Title', 'Bins and glass'))
  openFact('Repeat')
  fireEvent.change(screen.getByLabelText('How it repeats'), { target: { value: 'after_done' } })
  type('After', '3')
  fireEvent.click(screen.getByRole('button', { name: 'Save' }))
  openFact('Reminder')
  type('When to remind', '15')
  fireEvent.change(await screen.findByLabelText('Remind again'), { target: { value: '10' } })
  openFact('Priority')
  fireEvent.click(screen.getByRole('button', { name: 'High' }))
  openFact('Who')
  fireEvent.click(screen.getByRole('checkbox', { name: 'You' }))
  fireEvent.click(screen.getByRole('button', { name: 'Add a checklist' }))
  openFact('Labels')
  for (const [label, text] of [
    ['Add to the checklist', 'Glass'],
    ['New label', 'kitchen'],
  ] as const) {
    type(label, text)
    fireEvent.click(screen.getByRole('button', { name: 'Add' }))
    await screen.findByRole('checkbox', { name: text })
  }
  fireEvent.click(screen.getByRole('button', { name: 'Write a note' }))
  type('Text of the note', 'Behind the **shed**')
  fireEvent.click(screen.getByRole('button', { name: 'Save' }))
  expect((await screen.findByText('shed')).tagName).toBe('STRONG')
  await vi.waitFor(() => {
    expect(onServer()).toMatchObject({
      title: 'Bins and glass',
      priority: 'high',
      assignees: [server.me.id],
      checklist: [{ text: 'Glass', done: false }],
      repeat: { rule: { from: 'completion', every: 3, unit: 'days' } },
      reminder: { minutes_before: 15, nag_every_minutes: 10 },
      notes: { current: { text: 'Behind the **shed**' }, others: [] },
    })
  })
  expect(onServer()?.labels).toHaveLength(1)
})

it('draws emojis as icons until a person on this device wants them left alone, and never changes the text', async () => {
  await sendToServer({ type: 'set_title', task, title: { seen: onServer()?.title ?? '', to: '❤️ Bins' } })
  await show()
  const link = await screen.findByRole('link', { name: '❤️ Bins' })
  expect(link.querySelector('svg')).toBeTruthy()
  expect(link.textContent).toBe('❤️ Bins')
  await openSettings()
  fireEvent.click(screen.getByRole('radio', { name: 'Leave them as they are' }))
  location.hash = '#/'
  dispatchEvent(new HashChangeEvent('hashchange'))
  const plain = await screen.findByRole('link', { name: '❤️ Bins' })
  expect(plain.querySelector('svg')).toBeNull()
  expect(onServer()?.title).toBe('❤️ Bins')
})

it('moves a task to tomorrow with one press, and keeps its time', async () => {
  const before = onServer()?.due
  await show()
  await openTask()
  openFact('Due')
  fireEvent.click(screen.getByRole('button', { name: /^Tomorrow/ }))
  await vi.waitFor(() => {
    expect(onServer()?.due?.date).not.toBe(before?.date)
  })
  expect(onServer()?.due?.time).toBe(before?.time)
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(screen.getByRole('button', { name: /^Due Tomorrow/ })).toBeTruthy()
})

it('takes the date off a task with one press', async () => {
  await show()
  await openTask()
  openFact('Due')
  fireEvent.click(screen.getByRole('button', { name: 'No date' }))
  await vi.waitFor(() => {
    expect(onServer()?.due).toBeNull()
  })
  expect(screen.getByRole('button', { name: 'Due + Add' })).toBeTruthy()
})

it('asks which ones to move when a repeating task gets a new day with one press', async () => {
  await sendToServer({
    type: 'set_repeat',
    task,
    repeat: { seen: null, to: { from: 'due', every: 1, cadence: { type: 'daily' } } },
  })
  const before = onServer()?.due?.date
  await show()
  await openTask()
  openFact('Due')
  fireEvent.click(screen.getByRole('button', { name: /^Tomorrow/ }))
  expect(onServer()?.due?.date).toBe(before)
  fireEvent.click(screen.getByRole('button', { name: 'Only this one' }))
  await vi.waitFor(() => {
    expect(onServer()?.due?.date).not.toBe(before)
  })
})

it('closes a detail when you press outside it, but not while something in it is unsaved', async () => {
  await show()
  await openTask()
  openFact('Due')
  type('Due time', '10:30')
  fireEvent.pointerDown(document.body)
  expect(screen.getByLabelText('Due time')).toHaveProperty('value', '10:30')
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }))
  fireEvent.pointerDown(document.body)
  expect(screen.queryByRole('dialog')).toBeNull()
  openFact('Who')
  fireEvent.focusIn(screen.getByRole('textbox', { name: 'Title' }))
  expect(screen.queryByRole('dialog')).toBeNull()
})

it('closes only the detail in use with Escape, and keeps what is unsaved in another', async () => {
  await show()
  await openTask()
  openFact('Due')
  type('Due time', '10:30')
  openFact('Priority')
  fireEvent.keyDown(document, { key: 'Escape' })
  expect(screen.queryByRole('dialog', { name: 'Priority' })).toBeNull()
  expect(screen.getByLabelText('Due time')).toHaveProperty('value', '10:30')
})

it('closes a detail with Escape, saves nothing, and returns to where you were', async () => {
  const before = onServer()?.due
  await show()
  await openTask()
  openFact('Due')
  type('Due time', '10:30')
  fireEvent.keyDown(document.body, { key: 'Escape' })
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(document.activeElement?.textContent).toMatch(/^Due/)
  expect(onServer()?.due).toEqual(before)
})

it('shows only what is set to somebody who can look but not change', async () => {
  const robin = { id: crypto.randomUUID(), kind: 'person', label: 'Robin', picture: null } as const
  await sendToServer({ type: 'set_member', project, user: robin.id, role: 'owner' })
  await sendToServer({ type: 'set_member', project, user: server.me.id, role: 'viewer' })
  await show()
  await openTask()
  expect(screen.getByRole('list', { name: 'Details' }).textContent).toMatch(/Due/)
  expect(screen.queryByText('Labels')).toBeNull()
  expect(screen.queryByText('+ Add')).toBeNull()
  expect(screen.queryByRole('button', { name: /^Due/ })).toBeNull()
})

it('lets people take turns, and somebody take one over', async () => {
  const robin = { id: crypto.randomUUID(), kind: 'person', label: 'Robin', picture: null } as const
  server.others = [robin]
  const me = server.me.id
  const turns = () => onServer()?.repeat?.turns
  await sendToServer({ type: 'set_member', project, user: robin.id, role: 'editor' })
  await show()
  await openTask()
  openFact('Who')
  expect(screen.queryByRole('button', { name: 'Take turns' })).toBeNull()
  openFact('Repeat')
  fireEvent.change(screen.getByLabelText('How it repeats'), { target: { value: 'after_done' } })
  fireEvent.click(screen.getByRole('button', { name: 'Save' }))
  await vi.waitFor(() => {
    expect(onServer()?.repeat).not.toBeNull()
  })
  openFact('Who')
  fireEvent.click(await screen.findByRole('button', { name: 'Take turns' }))
  await vi.waitFor(() => {
    expect(turns()).toEqual({ order: [me, robin.id], now: me })
  })
  expect(onServer()?.assignees).toEqual([me])

  fireEvent.click(await screen.findByRole('button', { name: 'Give this one to Robin' }))
  await vi.waitFor(() => {
    expect(onServer()?.assignees).toEqual([robin.id])
  })
  fireEvent.click(await screen.findByRole('button', { name: 'I’ll take this one' }))
  await vi.waitFor(() => {
    expect(turns()?.now).toBe(me)
  })
  fireEvent.click(screen.getByRole('link', { name: 'Back to Today' }))
  location.hash = '#/'
  dispatchEvent(new HashChangeEvent('hashchange'))
  expect(await screen.findByText('for you, then Robin')).toBeTruthy()

  await openTask()
  openFact('Who')
  fireEvent.click(screen.getByRole('button', { name: 'Stop taking turns' }))
  await vi.waitFor(() => {
    expect(turns()).toBeNull()
  })
})

it('changes the order of three people and leaves somebody out', async () => {
  const [robin, kim] = ['Robin', 'Kim'].map((label) => ({ id: crypto.randomUUID(), kind: 'person', label, picture: null }) as const)
  if (robin === undefined || kim === undefined) throw new Error('two people were made')
  server.others = [robin, kim]
  const me = server.me.id
  for (const { id } of server.others) await sendToServer({ type: 'set_member', project, user: id, role: 'editor' })
  const daily = { from: 'due', every: 1, cadence: { type: 'daily' } } as const
  await sendToServer({ type: 'set_repeat', task, repeat: { seen: null, to: daily } })
  await sendToServer({ type: 'set_turns', task, turns: { seen: null, to: { order: [me, robin.id], now: me } } })
  const order = () => onServer()?.repeat?.turns?.order
  await show()
  await openTask()
  openFact('Who')
  fireEvent.click(screen.getByRole('button', { name: 'Add Kim' }))
  fireEvent.click(await screen.findByRole('button', { name: 'Move Kim up' }))
  await vi.waitFor(() => {
    expect(order()).toEqual([me, kim.id, robin.id])
  })
  fireEvent.click(await screen.findByRole('button', { name: 'Leave Robin out' }))
  await vi.waitFor(() => {
    expect(order()).toEqual([me, kim.id])
  })
})

it('shows both versions of a note that was changed in two places, and loses neither', async () => {
  const basedOn = onServer()?.notes.current.written_by[0]
  if (basedOn === undefined) throw new Error('a note always has a first version')
  await sendToServer({ type: 'edit_notes', task, based_on: basedOn, text: 'Side gate' })
  await sendToServer({ type: 'edit_notes', task, based_on: basedOn, text: 'Back door' })
  await show()
  await openTask()
  expect(screen.getByText('Side gate')).toBeTruthy()
  expect(screen.getByText('Back door')).toBeTruthy()
  fireEvent.click(screen.getByRole('button', { name: 'Combine them' }))
  fireEvent.click(screen.getByRole('button', { name: 'Save' }))
  await vi.waitFor(() => {
    expect(onServer()?.notes).toMatchObject({ current: { text: 'Side gate\n\n---\n\nBack door' }, others: [] })
  })
})

it('keeps a half-written note when the page is left', async () => {
  await show()
  await openTask()
  fireEvent.click(screen.getByRole('button', { name: 'Write a note' }))
  type('Text of the note', 'Half a thou')
  location.hash = '#/'
  dispatchEvent(new HashChangeEvent('hashchange'))
  await vi.waitFor(() => {
    expect(onServer()?.notes.current.text).toBe('Half a thou')
  })
})

it('a deleted task can be put back from its own address', async () => {
  await show()
  await openTask()
  fireEvent.click(screen.getByRole('button', { name: 'More' }))
  fireEvent.click(screen.getByRole('button', { name: 'Move to the trash' }))
  await vi.waitFor(() => {
    expect(onServer()).toBeUndefined()
  })
  location.hash = `#/task/${task}`
  dispatchEvent(new HashChangeEvent('hashchange'))
  fireEvent.click(await screen.findByRole('button', { name: 'Put it back' }))
  expect(await screen.findByRole('textbox', { name: 'Title' })).toBeTruthy()
})

it('a finished task can still be corrected, except for how it repeats', async () => {
  await sendToServer({ type: 'complete_task', task, completed_at: new Date().toISOString() })
  await show()
  await openTask()
  openFact('Repeat')
  expect(screen.getByRole('group', { name: 'Repeat' }).matches(':disabled')).toBe(true)
  const title = type('Title', 'Bins and glass')
  fireEvent.blur(title)
  await vi.waitFor(() => {
    expect(onServer()?.title).toBe('Bins and glass')
  })
  expect(onServer()?.status.state).toBe('done')
})

it('says when no reminders reach the person, and turns them on for this device', async () => {
  reminderServer.ntfyIsOn = false
  await show()
  await openSettings()
  expect(await screen.findByText(/No reminders reach you now/)).toBeTruthy()
  fireEvent.click(screen.getByRole('checkbox', { name: 'On this device' }))
  await vi.waitFor(() => {
    expect(screen.queryByText(/No reminders reach you now/)).toBeNull()
  })
  expect(reminderServer.devices.size).toBe(1)
  fireEvent.click(screen.getByRole('checkbox', { name: 'In the ntfy app' }))
  expect(await screen.findByText('sysler-topic')).toBeTruthy()
})

it('explains an iPhone that the app belongs on the home screen first', async () => {
  browser.support = 'needs_home_screen'
  await show()
  await openSettings()
  expect(await screen.findByText(/Add to Home Screen/)).toBeTruthy()
  expect(screen.getByRole('checkbox', { name: 'On this device' })).toHaveProperty('disabled', true)
})

it('signing out takes this device off the list for reminders before the session ends', async () => {
  await show({
    signOut: async (clear) => {
      expect(reminderServer.devices.size).toBe(0)
      await clear()
      return { serverTold: true }
    },
  })
  await openSettings()
  fireEvent.click(await screen.findByRole('checkbox', { name: 'On this device' }))
  await vi.waitFor(() => {
    expect(reminderServer.devices.size).toBe(1)
  })
  fireEvent.click(screen.getByRole('button', { name: 'Sign out' }))
  expect(await screen.findByRole('button', { name: 'Sign in' })).toBeTruthy()
  expect(browser.current).toBeUndefined()
})

it('says when this device was dropped, and turns it on again', async () => {
  localStorage.setItem('sysler-reminder-device', 'device-gone')
  await show()
  await openSettings()
  expect(await screen.findByText(/no longer gets reminders/)).toBeTruthy()
  fireEvent.click(screen.getByRole('button', { name: 'Turn them on again' }))
  await vi.waitFor(() => {
    expect(screen.queryByText(/no longer gets reminders/)).toBeNull()
    expect(screen.getByRole('checkbox', { name: 'On this device' })).toHaveProperty('checked', true)
  })
  expect(reminderServer.devices.size).toBe(1)
})

it('a language still on its way at sign-out never becomes that of the next person', async () => {
  await show()
  await vi.waitFor(() => {
    expect(server.language).toBe('en')
  })
  let arrives: () => void = () => undefined
  const answer = server.answer.bind(server)
  const slow = vi.spyOn(server, 'answer').mockImplementation(async (request) => {
    const reply = await answer(request)
    if (request.method === 'PATCH') await new Promise<void>((resolve) => (arrives = resolve))
    return reply
  })
  personalLanguage.forget()
  pickLanguage('da')
  const exchanging = household?.exchange()
  await vi.waitFor(() => {
    expect(server.language).toBe('da')
  })
  household?.stop()
  personalLanguage.forget()
  arrives()
  await exchanging
  slow.mockRestore()
  expect(localStorage.getItem('sysler-language')).toBeNull()
})
