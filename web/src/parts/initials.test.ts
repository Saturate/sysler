import { expect, it } from 'vitest'
import { initialsOf } from './initials'

it.each([
  ['Tine', 'T'],
  ['Allan Kimmer Jensen', 'AJ'],
  ['Åse Ørsted', 'ÅØ'],
  ['tine.hansen@example.test', 'TH'],
  ['No name yet (9m75)', '?'],
  ['42', '?'],
  [undefined, '?'],
])('%s is shown as %s', (name, initials) => {
  expect(initialsOf(name)).toBe(initials)
})
