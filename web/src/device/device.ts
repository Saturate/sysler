import { type DBSchema, type IDBPDatabase, openDB } from 'idb'
import type { EventList, Person, Project, ProjectSync, Refusal, Task } from '../api/schema'
import type { Queued, Sent } from '../rules/rules'

export interface UnsentChange extends Queued {
  readonly by: string
}

export interface RefusedChange extends UnsentChange {
  readonly why: Refusal | 'invalid_request'
}

export interface Picture {
  readonly id: string
  readonly url: string
}

export interface SavedEvents {
  readonly from: string
  readonly zone: string
  readonly savedAt: number
  readonly list: EventList
}

export interface Saved {
  readonly me: Person | undefined
  readonly people: readonly Person[]
  readonly projects: readonly Project[]
  readonly sequences: ReadonlyMap<string, number>
  readonly tasks: readonly Task[]
  readonly unsent: readonly UnsentChange[]
  readonly recent: readonly Sent[]
  readonly refused: readonly RefusedChange[]
  readonly events: SavedEvents | undefined
  readonly pictures: readonly Picture[]
}

export interface Round {
  readonly settled: readonly string[]
  readonly sent: readonly Sent[]
  readonly refused: readonly RefusedChange[]
  readonly people: readonly Person[]
  readonly newPictures: readonly Picture[]
  readonly projects: ReadonlySet<string>
  readonly synced: readonly ProjectSync[]
}

interface DeviceDatabase extends DBSchema {
  me: { key: 'me'; value: Person }
  people: { key: string; value: Person }
  projects: { key: string; value: { project: Project; sequence: number } }
  tasks: { key: string; value: Task; indexes: { project: string } }
  unsent: { key: number; value: UnsentChange; indexes: { id: string } }
  recent: { key: number; value: Sent; indexes: { id: string } }
  refused: { key: string; value: RefusedChange }
  events: { key: 'events'; value: SavedEvents }
  pictures: { key: string; value: Picture }
}

const STORES = ['me', 'people', 'projects', 'tasks', 'unsent', 'recent', 'refused', 'events', 'pictures'] as const
const RECENT_KEPT = 50
const NAME = 'sysler-household'

export class Device {
  readonly #database: IDBPDatabase<DeviceDatabase>

  private constructor(database: IDBPDatabase<DeviceDatabase>) {
    this.#database = database
  }

  static async open(onTakenAway: () => void, name: string = NAME): Promise<Device> {
    const database = await openDB<DeviceDatabase>(name, 2, {
      upgrade: (upgrading, before) => {
        upgrading.createObjectStore('pictures', { keyPath: 'id' })
        if (before > 0) return
        upgrading.createObjectStore('me')
        upgrading.createObjectStore('people', { keyPath: 'id' })
        upgrading.createObjectStore('projects', { keyPath: 'project.id' })
        upgrading.createObjectStore('tasks', { keyPath: 'id' }).createIndex('project', 'project')
        upgrading.createObjectStore('unsent', { autoIncrement: true }).createIndex('id', 'id', { unique: true })
        upgrading.createObjectStore('recent', { autoIncrement: true }).createIndex('id', 'id', { unique: true })
        upgrading.createObjectStore('refused', { keyPath: 'id' })
        upgrading.createObjectStore('events')
      },
      blocking: () => {
        database.close()
        onTakenAway()
      },
      terminated: onTakenAway,
    })
    return new Device(database)
  }

  async read(): Promise<Saved> {
    const reading = this.#database.transaction(STORES, 'readonly')
    const [me, people, projects, tasks, unsent, recent, refused, events, pictures] = await Promise.all([
      reading.objectStore('me').get('me'),
      reading.objectStore('people').getAll(),
      reading.objectStore('projects').getAll(),
      reading.objectStore('tasks').getAll(),
      reading.objectStore('unsent').getAll(),
      reading.objectStore('recent').getAll(),
      reading.objectStore('refused').getAll(),
      reading.objectStore('events').get('events'),
      reading.objectStore('pictures').getAll(),
      reading.done,
    ])
    return {
      me,
      people,
      projects: projects.map(({ project }) => project),
      sequences: new Map(projects.map(({ project, sequence }) => [project.id, sequence])),
      tasks,
      unsent,
      recent,
      refused,
      events,
      pictures,
    }
  }

  async belongTo(person: Person): Promise<{ readonly wasSomeoneElse: boolean }> {
    const writing = this.#database.transaction(STORES, 'readwrite')
    const before = await writing.objectStore('me').get('me')
    const wasSomeoneElse = before !== undefined && before.id !== person.id
    if (wasSomeoneElse) {
      await Promise.all(STORES.map((store) => writing.objectStore(store).clear()))
    }
    await writing.objectStore('me').put(person, 'me')
    await writing.done
    return { wasSomeoneElse }
  }

  async keepUnsent(changes: readonly UnsentChange[]): Promise<void> {
    const writing = this.#database.transaction('unsent', 'readwrite', { durability: 'strict' })
    for (const change of changes) await writing.store.add(change)
    await writing.done
  }

  async finish(round: Round): Promise<void> {
    const writing = this.#database.transaction(STORES, 'readwrite')
    const [people, projects, tasks, unsent, recent, refused] = [
      writing.objectStore('people'),
      writing.objectStore('projects'),
      writing.objectStore('tasks'),
      writing.objectStore('unsent'),
      writing.objectStore('recent'),
      writing.objectStore('refused'),
    ]
    const removeTasksOf = async (project: string) => {
      const ids = await tasks.index('project').getAllKeys(project)
      await Promise.all(ids.map((id) => tasks.delete(id)))
    }

    for (const id of round.settled) {
      const key = await unsent.index('id').getKey(id)
      if (key !== undefined) await unsent.delete(key)
    }
    for (const change of round.refused) await refused.put(change)
    for (const change of round.sent) {
      const { action } = change
      if (action.type === 'undo') {
        const undone = await recent.index('id').getKey(action.action)
        if (undone !== undefined) await recent.delete(undone)
      } else await recent.add(change)
    }
    const kept = await recent.getAllKeys()
    for (const key of kept.slice(0, -RECENT_KEPT)) await recent.delete(key)

    for (const id of await projects.getAllKeys()) {
      if (round.projects.has(id)) continue
      await removeTasksOf(id)
      await projects.delete(id)
    }
    for (const { project, sequence, is_snapshot, removed, tasks: changed } of round.synced) {
      if (is_snapshot) await removeTasksOf(project.id)
      for (const id of removed) {
        const task = await tasks.get(id)
        if (task?.project === project.id) await tasks.delete(id)
      }
      for (const task of changed) await tasks.put(task)
      await projects.put({ project, sequence })
    }

    await people.clear()
    for (const person of round.people) await people.put(person)

    const pictures = writing.objectStore('pictures')
    const shown = new Set(round.people.map(({ picture }) => picture))
    for (const id of await pictures.getAllKeys()) if (!shown.has(id)) await pictures.delete(id)
    for (const picture of round.newPictures) await pictures.put(picture)
    await writing.done
  }

  async keepEvents(events: SavedEvents, person: string): Promise<void> {
    const writing = this.#database.transaction(['me', 'events'], 'readwrite')
    const me = await writing.objectStore('me').get('me')
    if (me?.id === person) await writing.objectStore('events').put(events, 'events')
    await writing.done
  }

  async forgetRefused(id: string): Promise<void> {
    await this.#database.delete('refused', id)
  }

  close(): void {
    this.#database.close()
  }
}
