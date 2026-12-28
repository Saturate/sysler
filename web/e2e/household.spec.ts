import { expect, type Page, test } from '@playwright/test'
import { bearerOf, boardWith, signIn, submit } from './people'

const titlesOn = (page: Page, column: string) =>
  page.getByRole('region', { name: column, exact: true }).locator('.task > .body > .name')

async function everythingKeptBy(page: Page): Promise<string> {
  return page.evaluate(async () => {
    const kept: unknown[] = [Object.entries(localStorage), Object.entries(sessionStorage), location.href, document.documentElement.outerHTML]
    for (const field of document.querySelectorAll('input')) kept.push(field.value)
    const whenDone = <Result>(request: IDBRequest<Result>) =>
      new Promise<Result>((resolve, reject) => {
        request.onsuccess = () => {
          resolve(request.result)
        }
        request.onerror = () => {
          reject(new Error('the database could not be read'))
        }
      })
    for (const { name } of await indexedDB.databases()) {
      if (name === undefined) continue
      const database = await whenDone(indexedDB.open(name))
      for (const store of database.objectStoreNames) {
        kept.push(await whenDone(database.transaction(store).objectStore(store).getAll()))
      }
      database.close()
    }
    for (const name of await caches.keys()) {
      for (const { url } of await (await caches.open(name)).keys()) kept.push(url)
    }
    return JSON.stringify(kept)
  })
}

test('a new project gets columns that can be changed', async ({ page }) => {
  await signIn(page, 'allan')
  const name = `Garden ${crypto.randomUUID().slice(0, 8)}`
  await page.goto('/#/new-project')
  await page.getByLabel('Name of the project').fill(name)
  await page.getByRole('button', { name: 'Add' }).click()
  const columns = page.getByRole('region', { name: 'Columns' })
  await columns.getByLabel('New column').fill('Waiting')
  await columns.getByRole('button', { name: 'Add' }).click()
  await columns.getByRole('button', { name: 'Move Waiting earlier' }).click()
  await columns.getByRole('button', { name: 'Remove the column Doing' }).click()
  await columns.getByRole('button', { name: 'Yes, remove' }).click()
  await expect(columns.getByRole('listitem')).toHaveCount(3)
  await page.getByLabel('New label').fill('roses')
  await page.getByRole('region', { name: 'Labels' }).getByRole('button', { name: 'Add' }).click()
  await expect(page.getByLabel('Name of the label roses')).toBeVisible()

  await page.getByRole('link', { name: 'Open the board' }).click()
  await expect(page.locator('.column h2')).toHaveText(['To do', 'Waiting', 'Done'])
  await page.getByLabel('Add a task to Waiting').fill('Order bulbs #roses')
  await page.keyboard.press('Enter')
  await expect(titlesOn(page, 'Waiting')).toHaveText(['Order bulbs'])
  await page.getByRole('checkbox', { name: 'Order bulbs' }).click()
  await expect(titlesOn(page, 'Done')).toHaveText(['Order bulbs'])
  await expect(page.getByText('not sent yet')).toHaveCount(0)
})

test('somebody who is added sees the project, may do what their role says, and loses it when removed', async ({
  page,
  browser,
  request,
}) => {
  const theirs = await (await browser.newContext()).newPage()
  await Promise.all([signIn(page, 'allan'), signIn(theirs, 'partner')])
  const board = await boardWith(request, await bearerOf(page), ['Paint'])
  const them = await theirs.evaluate(async (authorization) => {
    const reply = await fetch('/v1/me', { headers: { authorization } })
    const me: unknown = await reply.json()
    return typeof me === 'object' && me !== null && 'label' in me ? String(me.label) : ''
  }, await bearerOf(theirs))
  await page.goto(`/#/project/${board.project}`)
  await page.reload()
  const people = page.getByRole('region', { name: 'People' })
  await people.getByLabel('Add somebody').selectOption({ label: them })
  await people.getByLabel('What they can do').selectOption('Can look')
  await people.getByRole('button', { name: 'Add' }).click()
  await expect(people.getByLabel(`What ${them} can do`)).toHaveValue('viewer')
  await expect(page.getByText('not sent yet')).toHaveCount(0)

  const theirPaint = theirs.getByRole('checkbox', { name: 'Paint' })
  await theirs.goto(`/#/board/${board.project}`)
  await expect(async () => {
    await theirs.reload()
    await expect(theirPaint).toBeDisabled({ timeout: 1500 })
  }).toPass({ timeout: 8000 })
  await expect(theirs.getByRole('button', { name: 'Drag Paint' })).toHaveCount(0)

  await people.getByLabel(`What ${them} can do`).selectOption('Can change tasks')
  await expect(async () => {
    await theirs.reload()
    await expect(theirPaint).toBeEnabled({ timeout: 1500 })
  }).toPass({ timeout: 8000 })

  await people.getByRole('button', { name: `Remove ${them}` }).click()
  await people.getByRole('button', { name: 'Yes, remove' }).click()
  await expect(async () => {
    await theirs.reload()
    await expect(theirs.getByText('This project is not here')).toBeVisible({ timeout: 1500 })
  }).toPass({ timeout: 8000 })
  await theirs.context().close()
})

test('a calendar link is never shown again and never kept on the device', async ({ page }) => {
  await signIn(page, 'allan')
  await page.goto('/#/settings')
  const secret = crypto.randomUUID()
  const name = `Choir ${secret.slice(0, 4)}`
  const calendars = page.getByRole('region', { name: 'Calendars' })
  await calendars.getByLabel('Name', { exact: true }).fill(name)
  const link = calendars.getByLabel(/Private link/)
  await link.fill('http://calendar.example.test/private.ics')
  await calendars.getByRole('button', { name: 'Add the calendar' }).click()
  await expect(calendars.getByRole('alert')).toContainText('must start with https')
  await link.fill(`https://calendar.example.test/${secret}/private.ics`)
  await calendars.getByRole('button', { name: 'Add the calendar' }).click()
  await expect(calendars.getByRole('listitem').filter({ hasText: name })).toBeVisible()
  await expect(link).toHaveValue('')
  await page.goto('/#/week')
  await page.goto('/#/settings')
  await expect(calendars.getByRole('listitem').filter({ hasText: name })).toBeVisible()
  const kept = await everythingKeptBy(page)
  expect(kept).toContain(name)
  expect(kept).not.toContain(secret)

  await calendars.getByRole('button', { name: `Remove the calendar ${name}` }).click()
  await calendars.getByRole('button', { name: 'Yes, remove' }).click()
  await expect(calendars.getByRole('listitem').filter({ hasText: name })).toHaveCount(0)
})

test('search and the trash work without a connection', async ({ page, request, context }) => {
  await signIn(page, 'allan')
  const authorization = await bearerOf(page)
  const word = `kransekage${crypto.randomUUID().slice(0, 8)}`
  const board = await boardWith(request, authorization, ['Menu', `Old ${word}`])
  await submit(request, authorization, {
    type: 'add_checklist_item',
    task: board.task('Menu'),
    item: crypto.randomUUID(),
    text: `Order ${word}`,
  })
  await submit(request, authorization, { type: 'delete_task', task: board.task(`Old ${word}`) })
  await page.goto('/#/search')
  await page.reload()
  await expect(async () => {
    await page.getByLabel('Search all tasks').fill(word.toUpperCase())
    await expect(page.getByText('1 task', { exact: true })).toBeVisible({ timeout: 500 })
  }).toPass({ timeout: 5000 })
  await expect(page.getByRole('link', { name: 'Menu' })).toBeVisible()

  await context.setOffline(true)
  await page.goto('/#/trash')
  await page.getByRole('button', { name: `Put back Old ${word}` }).click()
  await page.goto('/#/search')
  await page.getByLabel('Search all tasks').fill(word)
  await expect(page.getByText('2 tasks', { exact: true })).toBeVisible()
  await context.setOffline(false)
})
