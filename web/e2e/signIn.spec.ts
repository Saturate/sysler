import { expect, type Page, test } from '@playwright/test'
import type { Action } from '../src/api/schema'
import { fillInSignIn, signIn } from './people'

const RENEW_BEFORE_EXPIRY_SECONDS = 60

function valueAt(value: unknown, key: string): unknown {
  return typeof value === 'object' && value !== null ? Reflect.get(value, key) : undefined
}

function claimOf(tokens: unknown, kind: string, claim: string): number {
  const token = valueAt(tokens, kind)
  const body = typeof token === 'string' ? token.split('.')[1] : undefined
  const claims: unknown = JSON.parse(Buffer.from(body ?? '', 'base64url').toString())
  const seconds = valueAt(claims, claim)
  if (typeof seconds !== 'number') throw new Error(`the ${kind} has no ${claim}`)
  return seconds
}

async function bearerOf(page: Page): Promise<string> {
  const asking = page.waitForRequest(/\/v1\/today/)
  await page.reload()
  const header = (await asking).headers()['authorization']
  if (header === undefined) throw new Error('the app asked for Today without a token')
  return header
}

async function storedOnDevice(page: Page): Promise<string[]> {
  return page.evaluate(async () => {
    const databases = await indexedDB.databases()
    return [...databases.map(({ name }) => name ?? ''), ...Object.keys(localStorage), ...Object.keys(sessionStorage)]
  })
}

test('signing in shows what is really due today', async ({ page, request }) => {
  const title = `Tag skrald ud ${crypto.randomUUID()} <img src=x>`
  await signIn(page, 'allan')
  const authorization = await bearerOf(page)
  const submit = async (action: Action) => {
    const reply = await request.post('/v1/actions', {
      headers: { authorization },
      data: { id: crypto.randomUUID(), action },
    })
    expect(reply.status(), await reply.text()).toBe(200)
  }
  const project = crypto.randomUUID()
  const today = await page.evaluate(() => new Intl.DateTimeFormat('sv-SE').format(new Date()))
  await submit({ type: 'create_project', project, name: 'Hjemmet' })
  const task = crypto.randomUUID()
  await submit({ type: 'create_task', task, project, title })
  await submit({
    type: 'set_due',
    task,
    applies_to: 'this_occurrence',
    due: { seen: null, to: { date: today, time: '08:00:00', zone: 'Europe/Copenhagen' } },
  })
  await page.reload()
  const shown = page.getByRole('region', { name: 'Today' }).getByRole('listitem').filter({ hasText: title })
  await expect(shown).toContainText('08:00')
  await expect(shown).toContainText('Hjemmet')
})

test('no token reaches an address, the console or a blocked request', async ({ page }) => {
  const addresses: string[] = []
  const said: string[] = []
  page.on('request', (request) => addresses.push(request.url()))
  page.on('console', (message) => said.push(message.text()))
  await signIn(page, 'allan')
  const token = (await bearerOf(page)).replace('Bearer ', '')
  expect(addresses.length).toBeGreaterThan(5)
  expect(addresses.filter((address) => address.includes(token) || address.includes('refresh_token'))).toEqual([])
  expect(said.filter((line) => line.includes(token) || line.includes('Content Security Policy'))).toEqual([])
  expect(new URL(page.url()).search).toBe('')
})

test('the page refuses scripts and addresses that are not its own', async ({ page }) => {
  await page.goto('/')
  const reached = await page.evaluate(async () => {
    const inline = document.createElement('script')
    inline.textContent = 'document.title = "ran"'
    document.head.append(inline)
    const elsewhere = await fetch('http://localhost:8446/v1/health').then(
      () => true,
      () => false,
    )
    return { inline: document.title === 'ran', elsewhere }
  })
  expect(reached).toEqual({ inline: false, elsewhere: false })
})

test('the renewal token can be used when the app wants to renew', async ({ page }) => {
  const answered = page.waitForResponse(/\/oidc\/token$/)
  await signIn(page, 'allan')
  const tokens: unknown = await (await answered).json()
  const usableFrom = claimOf(tokens, 'refresh_token', 'nbf')
  const expiresAt = claimOf(tokens, 'access_token', 'exp')
  expect(usableFrom).toBeLessThanOrEqual(expiresAt - RENEW_BEFORE_EXPIRY_SECONDS)
})

test('signing out leaves nothing behind and the next person has to say who they are', async ({ page }) => {
  await signIn(page, 'allan')
  expect(await storedOnDevice(page)).toContain('sysler-session')
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('button', { name: 'Sign in' })).toBeVisible()
  expect(await storedOnDevice(page)).toEqual([])
  await page.getByRole('button', { name: 'Sign in' }).click()
  await fillInSignIn(page, 'partner')
  await expect(page.getByRole('button', { name: 'Sign out' })).toBeVisible()
})

test('an answer to a sign-in that was not started here signs nobody in', async ({ page }) => {
  await page.goto('/callback?code=stolen&state=made-up')
  await expect(page.getByRole('alert')).toContainText('did not finish')
  await expect(page.getByRole('button', { name: 'Sign in' })).toBeVisible()
  expect(page.url()).not.toContain('stolen')
})
