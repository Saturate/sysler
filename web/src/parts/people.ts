import { t } from '@lingui/core/macro'
import type { Project, Turns } from '../api/schema'
import type { HouseholdState } from '../device/household'

export function canChange(project: Project, user: string): boolean {
  const role = project.members[user]
  return role === 'owner' || role === 'editor'
}

export function nameOf(user: string, state: HouseholdState): string {
  return user === state.me?.id ? t`You` : (state.people.get(user) ?? t`Someone`)
}

export function nameInText(user: string, state: HouseholdState): string {
  return user === state.me?.id ? t`you` : (state.people.get(user) ?? t`someone`)
}

export function nextInTurn({ order, now }: Turns, project: Project): string | undefined {
  const later = order.indexOf(now) + 1
  const next = [...order.slice(later), ...order.slice(0, later)].find((user) => canChange(project, user))
  return next === now ? undefined : next
}
