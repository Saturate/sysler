import { describe, expect, it } from 'vitest'
import { dateIn, monthOf, weekFrom } from './period'

describe('a month', () => {
  it('starts on a Monday and ends on a Sunday, with whole weeks around it', () => {
    const { title, days } = monthOf('2027-01-14')
    expect(title).toBe('January 2027')
    expect([days[0], days.at(-1), days.length]).toEqual(['2026-12-28', '2027-01-31', 35])
  })

  it('takes the weeks it needs: four for a February that starts on a Monday, six when it has to', () => {
    expect(monthOf('2027-02-10').days).toHaveLength(28)
    expect(monthOf('2027-05-31').days).toHaveLength(42)
  })

  it('turns to the first of the months beside it, over New Year and from the 31st', () => {
    expect(monthOf('2027-01-31')).toMatchObject({ previous: '2026-12-01', next: '2027-02-01' })
    expect(monthOf('2026-12-31')).toMatchObject({ previous: '2026-11-01', next: '2027-01-01' })
  })

  it('has every day once, also when the clocks change', () => {
    const { days } = monthOf('2027-03-28')
    expect(new Set(days).size).toBe(days.length)
    expect(days).toContain('2027-03-28')
    expect(days).toContain('2027-03-29')
  })
})

describe('a week', () => {
  it('is this week when it starts today, and says its dates otherwise', () => {
    expect(weekFrom('2026-12-29', '2026-12-29').title).toBe('This week')
    expect(weekFrom('2026-12-22', '2026-12-29').title).toBe('22 to 28 December')
    expect(weekFrom('2027-01-05', '2026-12-29').title).toBe('5 to 11 January 2027')
    expect(weekFrom('2027-01-29', '2027-01-05').title).toBe('29 January to 4 February')
  })

  it('turns seven days at a time', () => {
    expect(weekFrom('2026-12-29', '2026-12-29')).toMatchObject({ previous: '2026-12-22', next: '2027-01-05' })
  })
})

it('an address that is not a date is no date', () => {
  expect(['2027-02-30', '2027-13-01', 'soon', '', '2027-1-1'].map(dateIn)).toEqual(Array(5).fill(undefined))
  expect(dateIn('2028-02-29')).toBe('2028-02-29')
})
