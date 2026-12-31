import { expect, it } from 'vitest'
import { remindedAt } from './remindedAt'

const zone = 'Europe/Copenhagen'
const SIXTEEN_HOURS = 16 * 60

it('says the evening before for a task at noon', () => {
  const due = { date: '2027-01-03', time: '12:00:00', zone }
  expect(remindedAt(due, '09:00:00', SIXTEEN_HOURS)).toEqual({ date: '2027-01-02', time: '20:00:00', zone })
})

it('counts real hours when the clocks change, as the server does', () => {
  const spring = { date: '2027-03-28', time: '12:00:00', zone }
  expect(remindedAt(spring, '09:00:00', SIXTEEN_HOURS)).toEqual({ date: '2027-03-27', time: '19:00:00', zone })
  const autumn = { date: '2027-10-31', time: '12:00:00', zone }
  expect(remindedAt(autumn, '09:00:00', SIXTEEN_HOURS)).toEqual({ date: '2027-10-30', time: '21:00:00', zone })
})

it('uses the time the project picked for a task without one', () => {
  const due = { date: '2027-01-03', time: null, zone }
  expect(remindedAt(due, '08:30:00', 0)).toEqual({ date: '2027-01-03', time: '08:30:00', zone })
})

it('takes the first of two equal hours, and moves a time that does not exist forward', () => {
  const twice = { date: '2027-10-31', time: '02:30:00', zone }
  expect(remindedAt(twice, '09:00:00', 60)).toMatchObject({ date: '2027-10-31', time: '01:30:00' })
  const skipped = { date: '2027-03-14', time: '02:30:00', zone: 'America/New_York' }
  expect(remindedAt(skipped, '09:00:00', 0)).toMatchObject({ date: '2027-03-14', time: '03:30:00' })
})

it('does not guess in a time zone the browser has never heard of', () => {
  expect(remindedAt({ date: '2027-01-03', time: '12:00:00', zone: 'Mars/Olympus' }, '09:00:00', 0)).toBeUndefined()
})
