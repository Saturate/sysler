import { expect, it } from 'vitest'
import { languageOf } from './language'

it('takes the first language of the device that Sysler speaks', () => {
  expect(languageOf(['da-DK', 'en-US'])).toBe('da')
  expect(languageOf(['de-DE', 'DA'])).toBe('da')
  expect(languageOf(['en-GB', 'da'])).toBe('en')
})

it('is English when the device asks for none of them', () => {
  expect(languageOf(['fr-FR'])).toBe('en')
  expect(languageOf([])).toBe('en')
})
