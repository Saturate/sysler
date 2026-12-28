import { readFileSync } from 'node:fs'
import { beforeAll, describe, expect, it } from 'vitest'
import { initSync, Planner, type Queued, type Typed } from './built/browser'

interface Story {
  readonly me: string
  readonly start: { readonly projects: []; readonly tasks: [] }
  readonly steps: readonly Queued[]
  readonly looks: readonly { readonly day: string; readonly zone: string }[]
  readonly typed: readonly Typed[]
}

function isStory(value: unknown): value is Story {
  return typeof value === 'object' && value !== null && 'steps' in value && 'looks' in value && 'typed' in value
}

function saved(name: string): unknown {
  return JSON.parse(readFileSync(new URL(`../../../crates/browser/tests/${name}`, import.meta.url), 'utf8'))
}

function savedStory(): Story {
  const story = saved('story.json')
  if (!isStory(story)) throw new Error('story.json is not a story')
  return story
}

const ME = '00000000-0000-4000-8001-000000000001'

beforeAll(() => {
  initSync({ module: readFileSync(new URL('./built/browser_bg.wasm', import.meta.url)) })
})

describe('the rules in the browser', () => {
  it('end the story exactly as the server does', () => {
    const { me, start, steps, looks, typed } = savedStory()
    const planner = new Planner({ me, ...start })
    const ending = {
      replies: steps.map((step) => planner.submit(step)),
      due: looks.map(({ day, zone }) => planner.dueOn(day, zone)),
      read: typed.map((line) => planner.quickAdd(line)),
      visible: planner.visible(steps.at(-1)?.at ?? ''),
    }
    expect(ending).toEqual(saved('story_ending.json'))
  })

  it('carry on from a saved copy as if they had never stopped', () => {
    const { me, start, steps } = savedStory()
    const withoutUndo = steps.filter(({ action }) => action.type !== 'undo')
    const end = withoutUndo.at(-1)?.at ?? ''
    const whole = new Planner({ me, ...start })
    withoutUndo.forEach((step) => whole.submit(step))
    const first = new Planner({ me, ...start })
    withoutUndo.slice(0, 200).forEach((step) => first.submit(step))
    const { projects, tasks, trash } = first.visible(withoutUndo[199]?.at ?? '')
    const second = new Planner({ me, projects, tasks: [...tasks, ...trash] })
    withoutUndo.slice(200).forEach((step) => second.submit(step))
    expect(second.visible(end)).toEqual(whole.visible(end))
  })

  it('show nothing of a project you are not a member of', () => {
    const owned = new Planner({ me: ME, projects: [], tasks: [] })
    owned.submit({
      id: crypto.randomUUID(),
      at: '2027-01-05T10:00:00Z',
      action: { type: 'create_project', project: crypto.randomUUID(), name: 'Secret' },
    })
    const { projects, tasks } = owned.visible('2027-01-05T10:00:00Z')
    const stranger = new Planner({ me: crypto.randomUUID(), projects, tasks })
    expect(stranger.visible('2027-01-05T10:00:00Z').projects).toEqual([])
  })

  it('say what is wrong with something they cannot read, and still work after', () => {
    const planner = new Planner({ me: ME, projects: [], tasks: [] })
    expect(() => planner.dueOn('2027-13-01', 'Europe/Copenhagen')).toThrow(/month/)
    expect(() => planner.dueOn('2027-01-01', 'Mars/Base')).toThrow()
    expect(planner.dueOn('2027-01-01', 'Europe/Copenhagen')).toEqual({ overdue: [], due: [] })
  })
})
