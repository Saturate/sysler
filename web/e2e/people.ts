import { expect, type Page } from '@playwright/test'
import people from '../../rauthy/users.json' with { type: 'json' }

function passwordOf(username: string): string {
  const person = people.find(({ preferred_username }) => preferred_username === username)
  if (person === undefined) throw new Error(`rauthy/users.json has no ${username}`)
  return person.password.Plain
}

export async function fillInSignIn(page: Page, username: string): Promise<void> {
  await page.getByLabel('E-Mail').fill(`${username}@example.test`)
  await page.getByRole('checkbox', { name: 'I consent to the' }).check({ force: true })
  await page.locator('form button[type=submit]').click()
  const password = page.locator('input[type=password]')
  await password.fill(passwordOf(username))
  await password.press('Enter')
}

export async function signIn(page: Page, username: string): Promise<void> {
  await page.goto('/')
  await page.getByRole('button', { name: 'Sign in' }).click()
  await fillInSignIn(page, username)
  await expect(page.getByRole('button', { name: 'Sign out' })).toBeVisible()
}
