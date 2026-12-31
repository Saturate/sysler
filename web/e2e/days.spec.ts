import { type APIRequestContext, expect, type Page, test } from '@playwright/test'
import { addTasksWhere, bearerOf, signIn, submit, taskDueToday } from './people'

const ZONE = 'Europe/Copenhagen'
const PHONE = { width: 390, height: 844 }
const DESK = { width: 1280, height: 860 }

test.use({ serviceWorkers: 'block' })

function dayFromNow(days: number): string {
  const today = new Intl.DateTimeFormat('sv-SE', { timeZone: ZONE }).format(new Date())
  return new Date(Date.parse(`${today}T00:00:00Z`) + days * 86_400_000).toISOString().slice(0, 10)
}

function longDate(date: string): string {
  return new Intl.DateTimeFormat('en-GB', { weekday: 'long', day: 'numeric', month: 'long', timeZone: 'UTC' }).format(
    new Date(`${date}T00:00:00Z`),
  )
}

async function taskOn(page: Page, request: APIRequestContext, date: string): Promise<{ task: string; title: string; authorization: string }> {
  const authorization = await bearerOf(page)
  const title = `Paint ${crypto.randomUUID().slice(0, 8)}`
  const task = await taskDueToday(request, authorization, title)
  const seen = { date: dayFromNow(0), time: '08:00:00', zone: ZONE }
  await submit(request, authorization, {
    type: 'set_due',
    task,
    applies_to: 'this_occurrence',
    due: { seen, to: { ...seen, date } },
  })
  return { task, title, authorization }
}

test('the weeks can be turned, and a week far away has its tasks and events', async ({ page, request }) => {
  const [first, day] = [dayFromNow(14), dayFromNow(16)]
  await page.route('**/v1/events*', async (route) => {
    const event = { calendar: 'c', title: 'Skiing', location: null, is_private: false, starts: { date: day }, ends: { date: day } }
    await route.fulfill({ json: { calendars: [], incomplete: [], events: [event] } })
  })
  await signIn(page, 'allan')
  const { title } = await taskOn(page, request, day)
  await page.goto('/#/week')
  await page.reload()
  await expect(page.getByRole('heading', { name: 'This week' })).toBeVisible()

  const next = page.getByRole('link', { name: 'Next week' })
  await next.focus()
  await page.keyboard.press('Enter')
  await expect(next).toHaveAttribute('href', `#/week/${first}`)
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(new RegExp(`#/week/${first}$`))
  await expect(next).toBeFocused()
  const third = page.locator('.day').nth(2)
  await expect(third.getByRole('link', { name: title })).toBeVisible()
  await expect(third.getByText('Skiing')).toBeVisible()

  await page.getByRole('link', { name: 'Previous week' }).click()
  await expect(page.getByRole('link', { name: title })).toHaveCount(0)
  await page.getByRole('navigation', { name: 'Other days' }).getByRole('link', { name: 'Today' }).click()
  await expect(page.getByRole('heading', { name: 'This week' })).toBeVisible()
})

test('a task dragged to another day of the month is due that day, at the same time', async ({ page, request }) => {
  await page.setViewportSize(DESK)
  const [from, to] = [`${dayFromNow(40).slice(0, 7)}-10`, `${dayFromNow(40).slice(0, 7)}-19`]
  await signIn(page, 'allan')
  const { task, title, authorization } = await taskOn(page, request, from)
  await page.goto(`/#/month/${from}`)
  await page.reload()
  const entry = page.getByRole('region', { name: longDate(from) }).getByRole('listitem').filter({ hasText: title })
  const place = page.getByRole('region', { name: longDate(to) })
  await expect(entry).toBeVisible()
  await expect(entry).toContainText('08:00')

  const [start, end] = [await entry.boundingBox(), await place.boundingBox()]
  if (start === null || end === null) throw new Error('the days are not on the page')
  await page.mouse.move(start.x + start.width / 2, start.y + start.height / 2)
  await page.mouse.down()
  await page.mouse.move(end.x + end.width / 2, end.y + end.height / 2, { steps: 12 })
  await expect(place).toHaveClass(/over/)
  await page.mouse.up()
  await expect(place.getByRole('link', { name: title })).toBeVisible()
  await expect(async () => {
    const saved = await request.get(`/v1/tasks/${task}`, { headers: { authorization } })
    expect(await saved.json()).toMatchObject({ due: { date: to, time: '08:00:00', zone: ZONE } })
  }).toPass({ timeout: 5000 })
})

test('on a phone the month opens the day you touch, and a task added there is due that day', async ({ page, request }) => {
  await page.setViewportSize(PHONE)
  await signIn(page, 'allan')
  const month = dayFromNow(70).slice(0, 7)
  const { task, title, authorization } = await taskOn(page, request, `${month}-12`)
  await addTasksWhere(page, request, authorization, task)
  await page.goto(`/#/month/${month}-01`)
  await page.reload()
  const opened = page.getByRole('region', { name: 'The day you picked' })
  await expect(opened.getByRole('link', { name: title })).toHaveCount(0)
  await page.getByRole('link', { name: longDate(`${month}-12`), exact: true }).click()
  await expect(opened.getByRole('link', { name: title })).toBeVisible()

  const added = `Sand ${crypto.randomUUID().slice(0, 8)}`
  const line = opened.getByLabel(`Add a task to ${longDate(`${month}-12`)}`)
  await line.fill(added)
  await line.press('Enter')
  await expect(opened.getByRole('link', { name: added })).toBeVisible()
  await expect(page.locator('html')).toHaveJSProperty('scrollLeft', 0)
})
