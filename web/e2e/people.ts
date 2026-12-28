import { type APIRequestContext, expect, type Page } from '@playwright/test'
import people from '../../rauthy/users.json' with { type: 'json' }
import type { Action } from '../src/api/schema'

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
  await expect(page.getByRole('region', { name: 'Today' })).toBeVisible()
}

export async function openSettings(page: Page): Promise<void> {
  await page.getByRole('link', { name: 'Settings' }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
}

export async function bearerOf(page: Page): Promise<string> {
  const asking = page.waitForRequest(/\/v1\/me$/)
  await page.reload()
  const header = (await asking).headers()['authorization']
  if (header === undefined) throw new Error('the app asked who it is without a token')
  return header
}

export async function submit(request: APIRequestContext, authorization: string, action: Action): Promise<void> {
  const reply = await request.post('/v1/actions', {
    headers: { authorization },
    data: { id: crypto.randomUUID(), action },
  })
  expect(reply.status(), await reply.text()).toBe(200)
}

export async function taskDueToday(request: APIRequestContext, authorization: string, title: string): Promise<string> {
  const [project, task] = [crypto.randomUUID(), crypto.randomUUID()]
  const zone = 'Europe/Copenhagen'
  const date = new Intl.DateTimeFormat('sv-SE', { timeZone: zone }).format(new Date())
  await submit(request, authorization, { type: 'create_project', project, name: 'Hjemmet' })
  await submit(request, authorization, { type: 'create_task', task, project, title })
  await submit(request, authorization, {
    type: 'set_due',
    task,
    applies_to: 'this_occurrence',
    due: { seen: null, to: { date, time: '08:00:00', zone } },
  })
  return task
}
