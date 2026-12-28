import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { initSync, type Queued, type Typed } from './built/browser'

export interface Story {
  readonly me: string
  readonly start: { readonly projects: []; readonly tasks: [] }
  readonly steps: readonly Queued[]
  readonly looks: readonly { readonly day: string; readonly zone: string }[]
  readonly typed: readonly Typed[]
}

function isStory(value: unknown): value is Story {
  return typeof value === 'object' && value !== null && 'steps' in value && 'looks' in value && 'typed' in value
}

export function saved(name: string): unknown {
  return JSON.parse(readFileSync(join(import.meta.dirname, '../../../crates/browser/tests', name), 'utf8'))
}

export function savedStory(): Story {
  const story = saved('story.json')
  if (!isStory(story)) throw new Error('story.json is not a story')
  return story
}

export function loadRulesFromDisk(): void {
  initSync({ module: readFileSync(join(import.meta.dirname, 'built/browser_bg.wasm')) })
}
