import { type Api, dataOf, RequestRefused } from '../api/client'
import type { Action, EventList, Person, Refusal, Task } from '../api/schema'
import { type Day, type DueNow, Planner, type QuickAddReply, type Visible } from '../rules/rules'
import { SignInNeeded } from '../session/session'
import type { Device, RefusedChange, SavedEvents } from './device'
import { addDays, dayIn } from '../parts/dates'
import { AppPasswords } from './appPasswords'
import { CalendarLinks } from './calendarLinks'
import { exchange, type PersonalChoices } from './exchange'

export type Link = 'checking' | 'up_to_date' | 'out_of_reach' | 'sign_in_needed' | 'not_allowed' | 'device_trouble'

export type Submitted =
  | { readonly result: 'accepted'; readonly ids: readonly string[] }
  | { readonly result: 'refused'; readonly why: Refusal }

export interface HouseholdState extends Visible {
  readonly me: Person | undefined
  readonly people: ReadonlyMap<string, string>
  readonly pictures: ReadonlyMap<string, string>
  readonly unsent: number
  readonly refused: readonly RefusedChange[]
  readonly events: SavedEvents | undefined
  readonly isCalendarInTrouble: boolean
  readonly link: Link
}

const LOOK_EVERY_MS = 5_000
const EVENTS_KEPT_MS = 5 * 60_000
const DAYS_OF_EVENTS = 7
const EXCHANGE_LOCK = 'sysler-exchange'
const CHANGED = 'sysler-household-changed'
const NOTHING: HouseholdState = {
  me: undefined,
  people: new Map(),
  pictures: new Map(),
  projects: [],
  tasks: [],
  trash: [],
  unsent: 0,
  refused: [],
  events: undefined,
  isCalendarInTrouble: false,
  link: 'checking',
}

function isTimeout(error: unknown): boolean {
  return error instanceof DOMException && error.name === 'TimeoutError'
}

function linkAfter(error: unknown): Link {
  if (error instanceof SignInNeeded) return 'sign_in_needed'
  if (error instanceof RequestRefused) return error.code === 'missing_scope' ? 'not_allowed' : 'out_of_reach'
  if (error instanceof TypeError || isTimeout(error)) return 'out_of_reach'
  console.error(error)
  return 'device_trouble'
}

export class Household {
  readonly #api: Api
  readonly #device: Device
  readonly appPasswords: AppPasswords
  readonly calendars: CalendarLinks
  readonly #zone: string
  readonly #choices: PersonalChoices
  readonly #listeners = new Set<() => void>()
  readonly #otherTabs = new BroadcastChannel(CHANGED)
  #state = NOTHING
  #planner: Planner | undefined
  #turn: Promise<unknown> = Promise.resolve()
  #exchanging: Promise<void> | undefined
  #askedAgain = false
  readonly #stopping = new AbortController()
  #isReadingCalendars = false

  constructor(api: Api, device: Device, zone: string, choices: PersonalChoices) {
    this.#api = api
    this.#device = device
    this.#zone = zone
    this.#choices = choices
    this.appPasswords = new AppPasswords(api)
    this.calendars = new CalendarLinks(api, () => this.readCalendars(0))
    this.#otherTabs.onmessage = () => {
      void this.#reload().catch(() => undefined)
    }
  }

  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }

  readonly current = (): HouseholdState => this.#state

  async showSaved(): Promise<void> {
    await this.#reload()
  }

  keepUpToDate(): () => void {
    const look = () => {
      if (document.visibilityState === 'visible') void this.exchange()
    }
    const every = setInterval(look, LOOK_EVERY_MS)
    window.addEventListener('online', look)
    document.addEventListener('visibilitychange', look)
    look()
    return () => {
      clearInterval(every)
      window.removeEventListener('online', look)
      document.removeEventListener('visibilitychange', look)
    }
  }

  search(text: string): readonly Task[] {
    return this.#planner?.search(text) ?? []
  }

  days(from: string, to: string, zone: string): Readonly<Record<string, Day | undefined>> {
    return this.#planner?.days(from, to, zone) ?? {}
  }

  dueOn(day: string, zone: string): DueNow {
    return this.#planner?.dueOn(day, zone) ?? { overdue: [], due: [], done: [] }
  }

  understand(text: string, project: string | null, zone: string): QuickAddReply | undefined {
    if (text.trim() === '') return undefined
    return this.#planner?.quickAdd({ text, at: new Date().toISOString(), zone, project })
  }

  submit(...actions: readonly Action[]): Promise<Submitted> {
    return this.#inTurn(async () => {
      const [planner, me] = [this.#planner, this.#state.me]
      if (planner === undefined || me === undefined) throw new Error('nothing is loaded yet')
      const at = new Date().toISOString()
      const changes = actions.map((action) => ({ id: crypto.randomUUID(), at, action, by: me.id }))
      for (const change of changes) {
        const reply = planner.submit(change)
        if (reply.result === 'accepted') continue
        await this.#rebuild()
        return reply
      }
      try {
        await this.#device.keepUnsent(changes)
      } catch (error) {
        await this.#rebuild()
        throw error
      }
      this.#show({ ...planner.visible(at), unsent: this.#state.unsent + changes.length })
      this.#otherTabs.postMessage(null)
      void this.exchange()
      return { result: 'accepted', ids: changes.map(({ id }) => id) }
    })
  }

  exchange(): Promise<void> {
    if (this.#exchanging !== undefined) {
      this.#askedAgain = true
      return this.#exchanging
    }
    this.#exchanging = this.#exchangeUntilQuiet().finally(() => {
      this.#exchanging = undefined
    })
    return this.#exchanging
  }

  async rename(name: string): Promise<void> {
    await dataOf(this.#api.PUT('/v1/me/name', { body: { name } }))
    await this.exchange()
  }

  async forgetRefused(id: string): Promise<void> {
    await this.#device.forgetRefused(id)
    this.#otherTabs.postMessage(null)
    await this.#reload()
  }

  stop(): void {
    this.#stopping.abort()
    this.#otherTabs.close()
    this.#device.close()
  }

  async #exchangeUntilQuiet(): Promise<void> {
    do {
      this.#askedAgain = false
      const link = await this.#exchangeOnce()
      if (this.#isStopped()) return
      this.#show({ link })
    } while (this.#wasAskedAgain())
  }

  async #exchangeOnce(): Promise<Link> {
    try {
      await navigator.locks.request(EXCHANGE_LOCK, () => exchange(this.#api, this.#device, this.#choices, this.#stopping.signal, () => this.#reload()))
      await this.#reload()
      this.#otherTabs.postMessage(null)
      void this.readCalendars(EVENTS_KEPT_MS)
      return 'up_to_date'
    } catch (error) {
      if (this.#isStopped()) return 'checking'
      return linkAfter(error)
    }
  }

  async readCalendars(goodForMs: number): Promise<void> {
    const { me, events } = this.#state
    const from = dayIn(this.#zone)
    const isFresh =
      events?.from === from && events.zone === this.#zone && Date.now() - events.savedAt < goodForMs
    if (me === undefined || isFresh || this.#isReadingCalendars) return
    this.#isReadingCalendars = true
    try {
      const list = await this.#readEvents(from, addDays(from, DAYS_OF_EVENTS - 1))
      const read = { from, zone: this.#zone, savedAt: Date.now(), list }
      if (this.#isStopped() || this.#state.me?.id !== me.id) return
      this.#show({ events: read, isCalendarInTrouble: false })
      await this.#device.keepEvents(read, me.id)
    } catch {
      if (!this.#isStopped()) this.#show({ isCalendarInTrouble: true })
    } finally {
      this.#isReadingCalendars = false
    }
  }

  hasSavedEvents(from: string, to: string): boolean {
    const { events } = this.#state
    return events?.zone === this.#zone && events.from <= from && to <= addDays(events.from, DAYS_OF_EVENTS - 1)
  }

  async eventsBetween(from: string, to: string): Promise<EventList | undefined> {
    try {
      return await this.#readEvents(from, to)
    } catch {
      return undefined
    }
  }

  #readEvents(from: string, to: string): Promise<EventList> {
    return dataOf(this.#api.GET('/v1/events', { params: { query: { from, to, zone: this.#zone } } }))
  }

  #isStopped(): boolean {
    return this.#stopping.signal.aborted
  }

  #wasAskedAgain(): boolean {
    return this.#askedAgain
  }

  #reload(): Promise<void> {
    return this.#inTurn(() => this.#rebuild())
  }

  async #rebuild(): Promise<void> {
    const { me, people, projects, tasks, unsent, recent, refused, events, pictures } = await this.#device.read()
    if (me === undefined) return
    const planner = new Planner({ me: me.id, projects, tasks, recent })
    const mine = unsent.filter(({ by }) => by === me.id)
    for (const change of mine) planner.submit(change)
    this.#planner?.free()
    this.#planner = planner
    const urls = new Map(pictures.map(({ id, url }) => [id, url]))
    this.#show({
      ...planner.visible(new Date().toISOString()),
      me,
      people: new Map(people.map(({ id, label }) => [id, label])),
      pictures: new Map(
        people.flatMap(({ id, picture }) => {
          const url = picture == null ? undefined : urls.get(picture)
          return url === undefined ? [] : [[id, url] as const]
        }),
      ),
      unsent: mine.length,
      refused,
      events,
    })
  }

  #inTurn<Result>(work: () => Promise<Result>): Promise<Result> {
    const turn = this.#turn.then(work)
    this.#turn = turn.catch(() => undefined)
    return turn
  }

  #show(changes: Partial<HouseholdState>): void {
    this.#state = { ...this.#state, ...changes }
    for (const listener of this.#listeners) listener()
  }
}
