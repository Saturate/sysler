import { expect, it } from 'vitest'
import type { RepeatRule } from '../../api/schema'
import { choiceFor, ruleFor } from './repeatChoice'

const RULES: readonly RepeatRule[] = [
  { from: 'completion', every: 5, unit: 'weeks' },
  { from: 'due', every: 2, cadence: { type: 'daily' } },
  { from: 'due', every: 1, cadence: { type: 'weekly', days: ['tuesday', 'friday'] } },
  { from: 'due', every: 1, cadence: { type: 'monthly_on', day: 31 } },
  { from: 'due', every: 3, cadence: { type: 'monthly_on_last_day' } },
  { from: 'due', every: 1, cadence: { type: 'yearly_on', month: 2, day: 29 } },
]

it.each(RULES)('changes nothing about a rule that was only looked at: %j', (rule) => {
  const due = '2027-02-28'
  expect(ruleFor(choiceFor(rule, due), due, rule)).toEqual(rule)
})

it('takes the weekday, the date and the month from the due date', () => {
  const due = '2027-01-31'
  const choice = choiceFor(undefined, due)
  expect(choice.days).toEqual(['sunday'])
  const cadence = (kind: 'monthly' | 'yearly') => ruleFor({ ...choice, kind }, due, undefined)
  expect(cadence('monthly')).toEqual({ from: 'due', every: 1, cadence: { type: 'monthly_on', day: 31 } })
  expect(cadence('yearly')).toEqual({ from: 'due', every: 1, cadence: { type: 'yearly_on', month: 1, day: 31 } })
})

it('keeps weekdays in the order of the week, whatever order they were ticked in', () => {
  const choice = { ...choiceFor(undefined, '2027-01-31'), kind: 'weekly', days: ['friday', 'monday'] } as const
  expect(ruleFor(choice, '2027-01-31', undefined)).toMatchObject({ cadence: { days: ['monday', 'friday'] } })
})
