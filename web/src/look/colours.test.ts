import { expect, it } from 'vitest'
import examples from '../../../crates/server/tests/project_colours.json' with { type: 'json' }
import { dotColour } from './colours'

it.each(examples)('project $project has the colour calendar apps are given', ({ project, css }) => {
  expect(dotColour(project)).toBe(css)
})
