import 'fake-indexeddb/auto'
import { openDB } from 'idb'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { connect } from '../api/client'
import type { Action, Person } from '../api/schema'
import { loadRulesFromDisk, savedStory } from '../rules/story'
import { SignInNeeded } from '../session/session'
import { Device } from './device'
import type { PersonalChoice, PersonalChoices } from './exchange'
import { Household } from './household'
import { PretendServer } from './pretendServer'

const HERE = 'https://sysler.example.test'
const me: Person = { id: savedStory().me, kind: 'person', label: 'Allan', picture: null }
const partner: Person = { id: '00000000-0000-4000-8001-000000000002', kind: 'person', label: 'Partner', picture: null }

const nothingPicked: PersonalChoice<never> & { readonly follow: () => void; readonly settle: () => void } = {
  unsent: () => undefined,
  usual: () => undefined,
  settle: () => undefined,
  follow: () => undefined,
  forget: () => undefined,
}
const noChoices: PersonalChoices = { theme: nothingPicked, language: nothingPicked }

type Way = (request: Request) => Promise<Response>

let server: PretendServer
let way: Way
let opened: Household[] = []

const straight: Way = (request) => server.answer(request)
const cut: Way = () => Promise.reject(new TypeError('offline'))

beforeAll(loadRulesFromDisk)

beforeEach(() => {
  server = new PretendServer(me)
  way = straight
  vi.stubGlobal('fetch', (request: Request) => way(request))
})

afterEach(() => {
  for (const household of opened) household.stop()
  opened = []
})

let phones = 0
function newPhone(): string {
  phones += 1
  return `phone-${phones}`
}

async function open(phone: string, accessToken = () => Promise.resolve('token')): Promise<Household> {
  const device = await Device.open(() => undefined, phone)
  const household = new Household(connect({ accessToken }, HERE), device, 'Europe/Copenhagen', noChoices)
  opened.push(household)
  await household.showSaved()
  return household
}

function close(household: Household): void {
  household.stop()
  opened = opened.filter((other) => other !== household)
}

const project = crypto.randomUUID()
const task = crypto.randomUUID()
const createProject: Action = { type: 'create_project', project, name: 'Home' }
const createTask: Action = { type: 'create_task', project, task, title: 'Bins' }

async function withATask(phone: string): Promise<Household> {
  const household = await open(phone)
  await household.exchange()
  await household.submit(createProject)
  await household.submit(createTask)
  await household.exchange()
  return household
}

function shown(household: Household) {
  const { projects, tasks, trash } = household.current()
  return { projects, tasks, trash }
}

describe('without a connection', () => {
  it('a change shows at once, survives closing the app, and is sent when there is a connection', async () => {
    const phone = newPhone()
    const household = await withATask(phone)
    way = cut
    await household.submit({ type: 'set_title', task, title: { seen: 'Bins', to: 'Bins and glass' } })
    await household.exchange()
    expect(household.current()).toMatchObject({ unsent: 1, link: 'out_of_reach' })
    close(household)

    const reopened = await open(phone)
    expect(reopened.current().tasks[0]?.title).toBe('Bins and glass')
    expect(server.visible().tasks[0]?.title).toBe('Bins')

    way = straight
    await reopened.exchange()
    expect(reopened.current()).toMatchObject({ unsent: 0, link: 'up_to_date' })
    expect(server.visible().tasks[0]?.title).toBe('Bins and glass')
  })

  it('a change the rules refuse is not kept', async () => {
    const household = await withATask(newPhone())
    way = cut
    const reply = await household.submit({ type: 'delete_task', task: crypto.randomUUID() })
    expect(reply).toEqual({ result: 'refused', why: 'not_found' })
    expect(household.current().unsent).toBe(0)
  })
})

it('a change that the server refuses is taken back and explained', async () => {
  const [mine, theirs] = [await withATask(newPhone()), await open(newPhone())]
  await theirs.exchange()
  way = cut
  await mine.submit({ type: 'set_repeat', task, repeat: { seen: null, to: null } })
  await mine.submit({ type: 'add_checklist_item', task, item: crypto.randomUUID(), text: 'Glass' })
  await mine.exchange()
  way = straight
  await theirs.submit({ type: 'delete_task', task })
  await theirs.exchange()
  await mine.exchange()
  const { refused, unsent, tasks } = mine.current()
  expect(refused.map(({ action, why }) => [action.type, why])).toContainEqual(['add_checklist_item', 'task_in_trash'])
  expect({ unsent, tasks }).toEqual({ unsent: 0, tasks: [] })
  for (const { id } of refused) await mine.forgetRefused(id)
  expect(mine.current().refused).toEqual([])
})

it('a change whose answer was lost is sent again and applied once', async () => {
  const household = await withATask(newPhone())
  const sent: string[] = []
  way = async (request) => {
    if (request.method !== 'POST') return straight(request)
    sent.push(await request.clone().text())
    const answer = await straight(request)
    if (sent.length === 1) throw new TypeError('the answer was lost')
    return answer
  }
  const before = server.accepted.size
  await household.submit({ type: 'complete_task', task, completed_at: '2027-01-05T10:00:00Z' })
  await household.exchange()
  await household.exchange()
  expect(sent).toHaveLength(2)
  expect(sent[1]).toBe(sent[0])
  expect(server.accepted.size).toBe(before + 1)
  expect(household.current()).toMatchObject({ unsent: 0, refused: [] })
})

it('a server in trouble does not make the app drop a change', async () => {
  const household = await withATask(newPhone())
  const troubles = [
    Response.json({ error: 'internal', message: '' }, { status: 500 }),
    Response.json({ error: 'busy', message: '' }, { status: 503 }),
    Response.json({ error: 'missing_scope', message: '' }, { status: 403 }),
    new Response('<h1>Bad gateway</h1>', { status: 502 }),
    new Response('<h1>Not found</h1>', { status: 404 }),
  ]
  way = cut
  await household.submit({ type: 'complete_task', task, completed_at: '2027-01-05T10:00:00Z' })
  await household.exchange()
  for (const trouble of troubles) {
    way = (request) => (request.method === 'POST' ? Promise.resolve(trouble.clone()) : straight(request))
    await household.exchange()
    expect(household.current()).toMatchObject({ unsent: 1, refused: [] })
  }
  way = straight
  await household.exchange()
  expect(household.current().unsent).toBe(0)
  expect(server.visible().tasks[0]?.status.state).toBe('done')
})

it('a project you can no longer see disappears from the device with its tasks', async () => {
  const phone = newPhone()
  const household = await withATask(phone)
  way = (request) =>
    new URL(request.url).pathname === '/v1/projects' ? Promise.resolve(Response.json([])) : straight(request)
  await household.exchange()
  expect(shown(household)).toEqual({ projects: [], tasks: [], trash: [] })
  close(household)
  const device = await Device.open(() => undefined, phone)
  expect(await device.read()).toMatchObject({ projects: [], tasks: [] })
  device.close()
})

it('nothing from the person before is shown or sent when someone else signs in', async () => {
  const phone = newPhone()
  const household = await withATask(phone)
  way = cut
  await household.submit({ type: 'set_title', task, title: { seen: 'Bins', to: 'Secret' } })
  await household.exchange()
  close(household)

  server = new PretendServer(partner)
  way = straight
  const theirs = await open(phone)
  await theirs.exchange()
  expect(theirs.current().me).toEqual(partner)
  expect(shown(theirs)).toEqual({ projects: [], tasks: [], trash: [] })
  expect(theirs.current().unsent).toBe(0)
  expect(server.accepted.size + server.refused.size).toBe(0)
})

it('an open tab stops showing the person before as soon as someone else has signed in', async () => {
  const household = await withATask(newPhone())
  server = new PretendServer(partner)
  way = (request) => (new URL(request.url).pathname === '/v1/projects' ? cut(request) : straight(request))
  await household.exchange()
  expect(household.current()).toMatchObject({ me: partner, link: 'out_of_reach' })
  expect(shown(household)).toEqual({ projects: [], tasks: [], trash: [] })
})

it('a change from a tab the person before left open is never sent as someone else', async () => {
  const phone = newPhone()
  const household = await withATask(phone)
  const before = server.accepted.size
  const device = await Device.open(() => undefined, phone)
  await device.keepUnsent([{
    id: crypto.randomUUID(),
    at: '2027-01-05T10:00:00Z',
    action: { type: 'delete_task', task },
    by: partner.id,
  }])
  await household.exchange()
  expect(server.accepted.size).toBe(before)
  expect((await device.read()).unsent).toEqual([])
  device.close()
})

it('what was refused for the person before is not shown to someone else', async () => {
  const phone = newPhone()
  const household = await withATask(phone)
  way = (request) =>
    request.method === 'POST'
      ? Promise.resolve(Response.json({ error: 'not_allowed', message: '' }, { status: 403 }))
      : straight(request)
  await household.submit({ type: 'delete_task', task })
  await household.exchange()
  expect(household.current().refused).toHaveLength(1)
  server = new PretendServer(partner)
  way = straight
  await household.exchange()
  expect(household.current().refused).toEqual([])
})

it('a task follows when another device moves it to another project and back', async () => {
  const [mine, theirs] = [await withATask(newPhone()), await open(newPhone())]
  const [first, last] = ['00000000-0000-4000-8000-000000000000', 'ffffffff-ffff-4fff-bfff-ffffffffffff']
  for (const id of [first, last]) await mine.submit({ type: 'create_project', project: id, name: 'Other' })
  let from: string = project
  for (const to of [first, last, first, project]) {
    await mine.submit({ type: 'move_task', task, project: { seen: from, to } })
    await mine.exchange()
    await theirs.exchange()
    expect(theirs.current().tasks.map((moved) => [moved.id, moved.project])).toEqual([[task, to]])
    from = to
  }
})

it('a task that is gone for good is gone from the other device', async () => {
  const [mine, theirs] = [await withATask(newPhone()), await open(newPhone())]
  const [extra, id] = [crypto.randomUUID(), crypto.randomUUID()]
  way = cut
  await mine.submit({ type: 'create_task', project, task: extra, title: 'Oops' })
  way = straight
  await mine.exchange()
  await theirs.exchange()
  expect(theirs.current().tasks).toHaveLength(2)
  const created = [...server.accepted].at(-1) ?? ''
  await server.answer(
    new Request(`${HERE}/v1/actions`, {
      method: 'POST',
      body: JSON.stringify({ id, action: { type: 'undo', action: created } }),
    }),
  )
  await theirs.exchange()
  expect(theirs.current().tasks.map((left) => left.id)).toEqual([task])
})

it('a server that starts over replaces what the device had', async () => {
  const household = await withATask(newPhone())
  server = new PretendServer(me, 1000)
  const restored: Action[] = [createProject, { type: 'create_task', project, task: crypto.randomUUID(), title: 'Restored' }]
  for (const action of [...restored, { type: 'archive_project', project, archived: true } as const]) {
    const body = JSON.stringify({ id: crypto.randomUUID(), action })
    await server.answer(new Request(`${HERE}/v1/actions`, { method: 'POST', body }))
  }
  await household.exchange()
  expect(household.current().tasks.map(({ title }) => title)).toEqual(['Restored'])
})

it('says when the device cannot save, instead of blaming the connection', async () => {
  const household = await withATask(newPhone())
  vi.spyOn(Device.prototype, 'finish').mockRejectedValue(new DOMException('full', 'QuotaExceededError'))
  await household.exchange()
  expect(household.current().link).toBe('device_trouble')
})

it('a change that cannot be saved is not shown as done', async () => {
  const household = await withATask(newPhone())
  vi.spyOn(Device.prototype, 'keepUnsent').mockRejectedValue(new DOMException('full', 'QuotaExceededError'))
  await expect(
    household.submit({ type: 'set_title', task, title: { seen: 'Bins', to: 'Glass' } }),
  ).rejects.toThrow('full')
  vi.restoreAllMocks()
  await household.submit({ type: 'set_priority', task, priority: { seen: 'normal', to: 'high' } })
  expect(household.current().tasks).toMatchObject([{ title: 'Bins', priority: 'high' }])
})

it('what is saved stays readable when the sign-in has run out', async () => {
  const phone = newPhone()
  close(await withATask(phone))
  const household = await open(phone, () => Promise.reject(new SignInNeeded()))
  await household.exchange()
  expect(household.current()).toMatchObject({ link: 'sign_in_needed', tasks: [{ title: 'Bins' }] })
})

it('another tab shows the change too', async () => {
  const phone = newPhone()
  const first = await withATask(phone)
  const second = await open(phone)
  way = cut
  await first.submit({ type: 'set_title', task, title: { seen: 'Bins', to: 'Glass' } })
  await vi.waitFor(() => {
    expect(second.current().tasks[0]?.title).toBe('Glass')
  })
})

function dice(seed: number): () => number {
  let state = seed
  return () => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0
    return state / 2 ** 32
  }
}

describe('two devices on a bad connection', () => {
  const seeds = Array.from({ length: 12 }, (_, seed) => seed + 1)

  it.each(seeds)('end up the same as the server, with nothing lost or done twice (%i)', async (seed) => {
    const roll = dice(seed)
    const names = [newPhone(), newPhone()]
    const phones = [await open(names[0] ?? ''), await open(names[1] ?? '')]
    await Promise.all(phones.map((phone) => phone.exchange()))
    let kept = 0
    way = async (request) => {
      const luck = roll()
      if (luck < 0.25) throw new TypeError('the request was lost')
      const answer = await server.answer(request)
      if (luck < 0.45) throw new TypeError('the answer was lost')
      return answer
    }

    const offset = Math.floor(roll() * 200)
    const steps = [...savedStory().steps.slice(0, 14), ...savedStory().steps.slice(offset, offset + 80)]
    for (const { action } of steps) {
      const which = roll() < 0.5 ? 0 : 1
      const phone = phones[which]
      if (phone === undefined) throw new Error('there are two phones')
      const reply = await phone.submit(action)
      if (reply.result === 'accepted') kept += 1
      const luck = roll()
      if (luck < 0.3) await phone.exchange()
      if (luck > 0.9) {
        close(phone)
        phones[which] = await open(names[which] ?? '')
      }
    }

    await Promise.all(phones.map((phone) => phone.exchange()))
    way = straight
    for (const phone of [...phones, ...phones]) await phone.exchange()
    for (const phone of phones) {
      expect(phone.current()).toMatchObject({ unsent: 0, link: 'up_to_date' })
      expect(shown(phone)).toEqual(server.visible())
    }
    const told = phones.flatMap((phone) => phone.current().refused.map(({ id }) => id))
    const silentlyLost = [...server.refused].filter((id) => !server.accepted.has(id) && !told.includes(id))
    expect(silentlyLost).toEqual([])
    expect(server.accepted.size + told.filter((id) => !server.accepted.has(id)).length).toBe(kept)
  })
})

describe('undo', () => {
  const complete: Action = { type: 'complete_task', task, completed_at: '2027-01-05T10:00:00Z' }

  async function submitted(household: Household, ...actions: readonly Action[]): Promise<readonly string[]> {
    const reply = await household.submit(...actions)
    if (reply.result === 'refused') throw new Error(reply.why)
    return reply.ids
  }

  function undoing(ids: readonly string[]): Action[] {
    return ids.toReversed().map((action) => ({ type: 'undo', action }))
  }

  it('takes back a change that was already sent, offline and after the app was closed', async () => {
    const phone = newPhone()
    const household = await withATask(phone)
    const ids = await submitted(household, complete)
    await household.exchange()
    expect(server.visible().tasks[0]?.status.state).toBe('done')
    close(household)

    way = cut
    const reopened = await open(phone)
    await submitted(reopened, ...undoing(ids))
    expect(reopened.current().tasks[0]?.status.state).toBe('open')
    way = straight
    await reopened.exchange()
    expect(server.visible().tasks[0]?.status.state).toBe('open')
    expect(await reopened.submit(...undoing(ids))).toEqual({ result: 'refused', why: 'nothing_to_undo' })
  })

  it('takes back everything that was done together, or nothing', async () => {
    const household = await withATask(newPhone())
    const added = crypto.randomUUID()
    const ids = await submitted(
      household,
      { type: 'create_task', project, task: added, title: 'Glass' },
      { type: 'set_priority', task: added, priority: { seen: 'normal', to: 'high' } },
    )
    await household.exchange()
    const label: Action = { type: 'set_label', task: added, label: crypto.randomUUID(), on: true }
    const title: Action = { type: 'set_title', task: added, title: { seen: 'Glass', to: 'Jars' } }
    expect(await household.submit(title, label)).toMatchObject({ result: 'refused' })
    expect(household.current().tasks.map((one) => one.title)).toContain('Glass')
    expect(household.current().unsent).toBe(0)

    await submitted(household, ...undoing(ids))
    await household.exchange()
    expect(server.visible().tasks.map(({ id }) => id)).toEqual([task])
  })

  it('does not take back what somebody changed since', async () => {
    const [mine, theirs] = [await withATask(newPhone()), await open(newPhone())]
    const ids = await submitted(mine, { type: 'set_title', task, title: { seen: 'Bins', to: 'Glass' } })
    await mine.exchange()
    await theirs.exchange()
    await submitted(theirs, { type: 'set_title', task, title: { seen: 'Glass', to: 'Jars' } })
    await theirs.exchange()
    await mine.exchange()
    expect(await mine.submit(...undoing(ids))).toEqual({ result: 'refused', why: 'changed_since' })
    expect(mine.current().tasks[0]?.title).toBe('Jars')
  })

  it('explains a refused change once, also when it was undone before it was sent', async () => {
    const [mine, theirs] = [await withATask(newPhone()), await open(newPhone())]
    await theirs.exchange()
    way = cut
    const ids = await submitted(mine, { type: 'set_title', task, title: { seen: 'Bins', to: 'Glass' } })
    await submitted(mine, ...undoing(ids))
    await mine.exchange()
    way = straight
    await submitted(theirs, { type: 'delete_task', task })
    await theirs.exchange()
    await mine.exchange()
    expect(mine.current().refused.map(({ action }) => action.type)).toEqual(['set_title'])
  })
})

describe('calendars', () => {
  const list = {
    calendars: [{ id: 'c', name: 'Family', owner: me.id, shared: true }],
    events: [
      { calendar: 'c', title: 'Dinner', is_private: false, starts: { date: '2027-01-05' }, ends: { date: '2027-01-05' } },
    ],
    incomplete: [],
  }

  it('are still there without a connection, after the app was closed', async () => {
    const phone = newPhone()
    server.events = list
    const before = await open(phone)
    await before.exchange()
    await vi.waitFor(() => {
      expect(before.current().events?.list).toEqual(list)
    })
    await vi.waitFor(async () => {
      const device = await Device.open(() => undefined, phone)
      expect((await device.read()).events?.list).toEqual(list)
    })
    close(before)

    way = cut
    const after = await open(phone)
    expect(after.current().events?.list).toEqual(list)
  })

  it('that cannot be read keep the last events and say so, while tasks still arrive', async () => {
    const household = await withATask(newPhone())
    await vi.waitFor(() => {
      expect(household.current().events).toBeDefined()
    })
    way = (request) =>
      new URL(request.url).pathname === '/v1/events' ? Promise.resolve(new Response(null, { status: 500 })) : straight(request)
    await household.readCalendars(0)
    expect(household.current()).toMatchObject({ isCalendarInTrouble: true, link: 'up_to_date' })
    expect(household.current().events).toBeDefined()
  })
})

describe('pictures of people', () => {
  const [first, second] = [crypto.randomUUID(), crypto.randomUUID()]
  const faceOf = (household: Household) => household.current().pictures.get(me.id)

  it('are fetched once, and are there without a connection', async () => {
    const phone = newPhone()
    server.me = { ...me, picture: first }
    const before = await open(phone)
    await before.exchange()
    await before.exchange()
    expect(server.picturesAsked).toEqual([first])
    close(before)

    way = cut
    expect(faceOf(await open(phone))).toMatch(/^data:image\/webp;base64,/)
  })

  it('are replaced and removed when the sign-in server does so', async () => {
    const household = await open(newPhone())
    server.me = { ...me, picture: first }
    await household.exchange()
    server.me = { ...me, picture: second }
    await household.exchange()
    expect(server.picturesAsked).toEqual([first, second])
    server.me = { ...me, picture: null }
    await household.exchange()
    expect(faceOf(household)).toBeUndefined()
  })

  it.each([
    ['cannot be found', () => Promise.resolve(Response.json({ error: 'not_found', message: 'gone' }, { status: 404 }))],
    ['never arrive', () => Promise.reject(new TypeError('cut off'))],
  ])('that %s do not keep tasks from arriving', async (_, answer) => {
    way = (request) => (request.url.includes('/v1/pictures/') ? answer() : straight(request))
    server.me = { ...me, picture: first }
    const household = await withATask(newPhone())
    expect(household.current().tasks).toHaveLength(1)
    expect(household.current().link).toBe('up_to_date')
  })

  it('get a place on a device that was used before there were pictures, and nothing is lost', async () => {
    const phone = newPhone()
    const change = { id: crypto.randomUUID(), at: new Date().toISOString(), action: createProject, by: me.id }
    const old = await openDB(phone, 1, {
      upgrade: (database) => {
        for (const name of ['me', 'events']) database.createObjectStore(name)
        for (const name of ['people', 'refused']) database.createObjectStore(name, { keyPath: 'id' })
        database.createObjectStore('projects', { keyPath: 'project.id' })
        database.createObjectStore('tasks', { keyPath: 'id' }).createIndex('project', 'project')
        for (const name of ['unsent', 'recent']) {
          database.createObjectStore(name, { autoIncrement: true }).createIndex('id', 'id', { unique: true })
        }
      },
    })
    await old.put('me', { id: me.id, kind: me.kind, label: me.label }, 'me')
    await old.add('unsent', change)
    old.close()

    const household = await open(phone)
    expect(household.current().projects).toHaveLength(1)
    server.me = { ...me, picture: first }
    await household.exchange()
    expect(server.accepted).toEqual(new Set([change.id]))
    expect(faceOf(household)).toBeDefined()
  })
})
