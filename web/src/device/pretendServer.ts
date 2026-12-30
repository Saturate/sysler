import type { EventList, Language, NewAction, Person, Project, Task, Theme } from '../api/schema'
import { themeNamed } from '../look/themes'
import { Planner } from '../rules/rules'

interface Changed {
  readonly task: string
  readonly at: number
}

function isNewAction(value: unknown): value is NewAction {
  return typeof value === 'object' && value !== null && 'id' in value && 'action' in value
}

export class PretendServer {
  me: Person
  others: readonly Person[] = []
  theme: Theme | null = null
  language: Language | null = null
  events: EventList = { calendars: [], events: [], incomplete: [] }
  readonly picturesAsked: string[] = []
  readonly accepted = new Set<string>()
  readonly refused = new Set<string>()
  readonly #first: number
  readonly #rules: Planner
  readonly #sequences = new Map<string, number>()
  readonly #changed = new Map<string, Changed[]>()

  constructor(me: Person, first = 1) {
    this.me = me
    this.#first = first
    this.#rules = new Planner({ me: me.id, projects: [], tasks: [], recent: [] })
  }

  visible() {
    return this.#rules.visible(new Date().toISOString())
  }

  async answer(request: Request): Promise<Response> {
    const { pathname, searchParams } = new URL(request.url)
    const project = /^\/v1\/projects\/([^/]+)\/sync$/.exec(pathname)?.[1]
    if (project !== undefined) return this.#sync(project, searchParams.get('after'))
    const picture = /^\/v1\/pictures\/([^/]+)$/.exec(pathname)?.[1]
    if (picture !== undefined) return this.#picture(picture)
    switch (pathname) {
      case '/v1/me':
        if (request.method === 'PATCH') this.#choose(await request.json())
        return Response.json({ ...this.me, theme: this.theme, language: this.language })
      case '/v1/me/name':
        this.#pickName(await request.json())
        return Response.json({ ...this.me, theme: this.theme, language: this.language })
      case '/v1/people':
        return Response.json([this.me, ...this.others])
      case '/v1/projects':
        return Response.json(
          this.visible().projects.map((seen) => ({ ...seen, sequence: this.#sequenceOf(seen.id) })),
        )
      case '/v1/events':
        return Response.json(this.events)
      case '/v1/actions':
        return this.#submit(await request.json())
      default:
        throw new Error(`nothing answers ${pathname}`)
    }
  }

  #picture(id: string): Response {
    this.picturesAsked.push(id)
    if (this.me.picture !== id) return Response.json({ error: 'not_found', message: 'gone' }, { status: 404 })
    return new Response('a face', { headers: { 'content-type': 'image/webp' } })
  }

  #pickName(body: unknown): void {
    if (typeof body !== 'object' || body === null || !('name' in body)) throw new Error('no name was sent')
    this.me = { ...this.me, label: String(body.name) }
  }

  #choose(body: unknown): void {
    if (typeof body !== 'object' || body === null) throw new Error('nothing was picked')
    if ('theme' in body) this.theme = themeNamed(String(body.theme)) ?? null
    if ('language' in body) this.language = body.language === 'da' ? 'da' : 'en'
  }

  #submit(body: unknown): Response {
    if (!isNewAction(body)) return Response.json({ error: 'invalid_request', message: 'unreadable' }, { status: 400 })
    const before = this.#everything()
    const reply = this.#rules.submit({ ...body, at: new Date().toISOString() })
    if (reply.result === 'refused') {
      this.refused.add(body.id)
      return Response.json({ error: reply.why, message: 'refused' }, { status: 409 })
    }
    this.accepted.add(body.id)
    this.#note(before, this.#everything())
    return Response.json(reply.outcome)
  }

  #sync(id: string, after: string | null): Response {
    const project = this.visible().projects.find((seen) => seen.id === id)
    if (project === undefined) return Response.json({ error: 'not_found', message: 'gone' }, { status: 404 })
    const tasks = [...this.#everything().tasks.values()].filter((task) => task.project === id)
    const cursor = after === null ? 0 : Number(after)
    const changed = new Set((this.#changed.get(id) ?? []).filter(({ at }) => at > cursor).map(({ task }) => task))
    const isSnapshot = cursor < this.#first || cursor > this.#sequenceOf(id)
    return Response.json({
      project,
      sequence: this.#sequenceOf(id),
      is_snapshot: isSnapshot,
      tasks: tasks.filter((task) => isSnapshot || changed.has(task.id)),
      removed: isSnapshot ? [] : [...changed].filter((task) => !tasks.some((present) => present.id === task)),
    })
  }

  #sequenceOf(project: string): number {
    return this.#sequences.get(project) ?? this.#first - 1
  }

  #everything(): Everything {
    const { projects, tasks, trash } = this.visible()
    return {
      projects: new Map(projects.map((project) => [project.id, project])),
      tasks: new Map([...tasks, ...trash].map((task) => [task.id, task])),
    }
  }

  #note(before: Everything, after: Everything): void {
    for (const [id, project] of after.projects) {
      if (!isSame(before.projects.get(id), project)) this.#advance(id)
    }
    for (const id of new Set([...before.tasks.keys(), ...after.tasks.keys()])) {
      const [was, is] = [before.tasks.get(id), after.tasks.get(id)]
      if (isSame(was, is)) continue
      for (const project of new Set([was?.project, is?.project])) {
        if (project !== undefined) this.#advance(project, id)
      }
    }
  }

  #advance(project: string, task?: string): void {
    const at = this.#sequenceOf(project) + 1
    this.#sequences.set(project, at)
    if (task !== undefined) this.#changed.set(project, [...(this.#changed.get(project) ?? []), { task, at }])
  }
}

interface Everything {
  readonly projects: ReadonlyMap<string, Project>
  readonly tasks: ReadonlyMap<string, Task>
}

function isSame(one: unknown, other: unknown): boolean {
  return JSON.stringify(one) === JSON.stringify(other)
}
