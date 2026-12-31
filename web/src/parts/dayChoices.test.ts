import { expect, it } from 'vitest'
import { dayChoices } from './dayChoices'

const daysFrom = (today: string) => dayChoices(today).map(({ id }) => id)

it('offers the coming Saturday and Monday', () => {
  expect(daysFrom('2026-12-30')).toEqual(['2026-12-30', '2026-12-31', '2027-01-02', '2027-01-04'])
})

it('offers a day once when tomorrow is also the weekend or next week', () => {
  expect(daysFrom('2027-01-01')).toEqual(['2027-01-01', '2027-01-02', '2027-01-04'])
  expect(daysFrom('2027-01-03')).toEqual(['2027-01-03', '2027-01-04'])
})

it('does not offer this weekend when it is already here, nor call today next week', () => {
  expect(daysFrom('2027-01-02')).toEqual(['2027-01-02', '2027-01-03', '2027-01-04'])
  expect(daysFrom('2027-01-04')).toEqual(['2027-01-04', '2027-01-05', '2027-01-09', '2027-01-11'])
})
