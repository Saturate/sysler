import type { Theme } from '../api/schema'

export const THEMES = ['freesia', 'clementine'] as const satisfies readonly Theme[]

export function themeNamed(name: string | null | undefined): Theme | undefined {
  return THEMES.find((known) => known === name)
}
