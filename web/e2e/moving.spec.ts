import { expect, type Locator, type Page, test } from '@playwright/test'
import { bearerOf, boardWith, signIn, submit } from './people'

const ZONE = 'Europe/Copenhagen'

function dayFromNow(days: number): string {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: ZONE }).format(Date.now() + days * 86_400_000)
}

async function middleOf(target: Locator): Promise<{ x: number; y: number }> {
  await target.scrollIntoViewIfNeeded()
  const box = await target.boundingBox()
  if (box === null) throw new Error('it is not on the screen')
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
}

async function dragWithMouse(page: Page, from: Locator, to: Locator): Promise<void> {
  const [start, end] = [await middleOf(from), await middleOf(to)]
  await page.mouse.move(start.x, start.y)
  await page.mouse.down()
  await page.mouse.move(start.x + 20, start.y + 10, { steps: 4 })
  await page.mouse.move(end.x, end.y, { steps: 12 })
  await expect(to).toHaveClass(/\b(over|before|after)\b/)
  await page.mouse.up()
}

const column = (page: Page, name: string) => page.getByRole('region', { name, exact: true })
const titlesIn = (place: Locator) => place.locator('.task > .body > .name')

function listenForBlockedStyles(page: Page): string[] {
  const blocked: string[] = []
  page.on('console', (message) => {
    if (/Content Security Policy/i.test(message.text())) blocked.push(message.text())
  })
  return blocked
}

test('a card goes where the mouse drops it, and to Done when it is finished', async ({ page, request }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const blocked = listenForBlockedStyles(page)
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint', 'Sand', 'Wax'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  const [todo, doing, done] = ['To do', 'Doing', 'Done'].map((name) => column(page, name))
  if (todo === undefined || doing === undefined || done === undefined) throw new Error('three columns are needed')
  await expect(titlesIn(todo)).toHaveText(['Paint', 'Sand', 'Wax'])
  const card = (title: string) => page.getByRole('listitem').filter({ hasText: title })

  await dragWithMouse(page, card('Wax').getByRole('link'), card('Paint'))
  await expect(titlesIn(todo)).toHaveText(['Wax', 'Paint', 'Sand'])
  await dragWithMouse(page, card('Wax').getByRole('link'), card('Paint'))
  await expect(titlesIn(todo)).toHaveText(['Paint', 'Wax', 'Sand'])
  await dragWithMouse(page, card('Paint').getByRole('link'), doing)
  await expect(titlesIn(doing)).toHaveText(['Paint'])
  await dragWithMouse(page, card('Sand').getByRole('link'), done)
  await expect(done.getByRole('checkbox', { name: 'Sand' })).toBeChecked()

  await expect(page).toHaveURL(new RegExp(`/board/${board.project}$`))
  await page.reload()
  await expect(titlesIn(todo)).toHaveText(['Wax'])
  await expect(titlesIn(doing)).toHaveText(['Paint'])
  await expect(titlesIn(done)).toHaveText(['Sand'])
  expect(blocked).toEqual([])
})

test('a task moves to the next day with the keyboard, and only that one when it repeats', async ({ page, request }) => {
  await signIn(page, 'allan')
  const authorization = await bearerOf(page)
  const title = `Bins ${crypto.randomUUID().slice(0, 8)}`
  const board = await boardWith(request, authorization, [title])
  const task = board.task(title)
  const due = { date: dayFromNow(1), time: '08:00:00', zone: ZONE }
  await submit(request, authorization, { type: 'set_due', task, applies_to: 'this_occurrence', due: { seen: null, to: due } })
  await submit(request, authorization, {
    type: 'set_repeat',
    task,
    repeat: { seen: null, to: { from: 'due', every: 1, cadence: { type: 'daily' } } },
  })
  await page.goto('/#/week')
  await page.reload()
  const days = page.locator('.day')
  await expect(days.nth(1).getByRole('link', { name: title })).toBeVisible()

  await page.getByRole('button', { name: `Drag ${title}` }).focus()
  await page.keyboard.press('Space')
  await expect(page.getByText(`Picked up ${title}.`)).toBeAttached()
  await page.keyboard.press('ArrowRight')
  await expect(days.nth(2)).toHaveClass(/over/)
  await page.keyboard.press('Space')
  await expect(days.nth(2).getByRole('link', { name: title })).toBeVisible()

  await expect(async () => {
    const saved = await request.get(`/v1/tasks/${task}`, { headers: { authorization } })
    expect(await saved.json()).toMatchObject({ due: { ...due, date: dayFromNow(2) }, repeat: { scheduled: due } })
  }).toPass({ timeout: 5000 })
})

test('the arrow keys move a card one place at a time', async ({ page, request }) => {
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint', 'Sand', 'Wax'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  const card = (title: string) => page.locator('.task:not([data-dnd-placeholder])').filter({ hasText: title })
  const drag = async (title: string, ...steps: readonly (readonly [string, Locator])[]) => {
    await page.getByRole('button', { name: `Drag ${title}` }).focus()
    await page.keyboard.press('Space')
    await expect(page.getByText(`Picked up ${title}.`)).toBeAttached()
    for (const [key, over] of steps) {
      await page.keyboard.press(key)
      await expect(over).toHaveClass(/\b(over|before|after)\b/)
    }
    await page.keyboard.press('Space')
  }
  await drag('Paint', ['ArrowDown', card('Sand')])
  await expect(titlesIn(column(page, 'To do'))).toHaveText(['Sand', 'Paint', 'Wax'])
  await drag('Wax', ['ArrowUp', card('Paint')])
  await expect(titlesIn(column(page, 'To do'))).toHaveText(['Sand', 'Wax', 'Paint'])
  await drag('Sand', ['ArrowRight', column(page, 'Doing')], ['ArrowRight', column(page, 'Done')])
  await expect(column(page, 'Done').getByRole('checkbox', { name: 'Sand' })).toBeChecked()
})

test('escape puts a card back', async ({ page, request }) => {
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint', 'Sand'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  await page.getByRole('button', { name: 'Drag Paint' }).focus()
  await page.keyboard.press('Space')
  await expect(page.getByText('Picked up Paint.')).toBeAttached()
  await page.keyboard.press('ArrowRight')
  await expect(column(page, 'Doing')).toHaveClass(/over/)
  await page.keyboard.press('Escape')
  await expect(page.locator('.over')).toHaveCount(0)
  await expect(titlesIn(column(page, 'To do'))).toHaveText(['Paint', 'Sand'])
})

test('a card follows a finger that waits, and the page scrolls for one that does not', async ({
  browser,
  browserName,
  request,
}) => {
  test.skip(browserName !== 'chromium', 'only Chromium lets a test move a finger')
  const context = await browser.newContext({ hasTouch: true, viewport: { width: 900, height: 700 } })
  const page = await context.newPage()
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint', 'Sand'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  const finger = await context.newCDPSession(page)
  const swipe = async (waitMs: number) => {
    const start = await middleOf(page.getByRole('link', { name: 'Paint' }))
    const end = await middleOf(column(page, 'Doing'))
    await finger.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [start] })
    await page.waitForTimeout(waitMs)
    for (let step = 1; step <= 12; step += 1) {
      const x = start.x + ((end.x - start.x) * step) / 12
      const y = start.y + ((end.y - start.y) * step) / 12
      await finger.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y }] })
    }
    await finger.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
  }
  await swipe(0)
  await expect(titlesIn(column(page, 'To do'))).toHaveText(['Paint', 'Sand'])
  await swipe(400)
  await expect(titlesIn(column(page, 'Doing'))).toHaveText(['Paint'])
  await context.close()
})

test('the menu does what dragging does, without dragging', async ({ page, request }) => {
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint', 'Sand'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  await page.getByLabel('Move Paint to').selectOption('Doing')
  await expect(titlesIn(column(page, 'Doing'))).toHaveText(['Paint'])
  await expect(titlesIn(column(page, 'To do'))).toHaveText(['Sand'])
})

test('several tasks change together, and one undo puts them all back', async ({ page, request }) => {
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint', 'Sand', 'Wax', 'Oil', 'Dry'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  const todo = column(page, 'To do')
  const select = async (...titles: readonly string[]) => {
    await page.getByRole('button', { name: 'Select several' }).click()
    for (const title of titles) await page.getByRole('checkbox', { name: `Select ${title}` }).check()
    await expect(page.getByText(`${titles.length} tasks selected`)).toBeVisible()
  }
  await select('Dry', 'Wax', 'Oil', 'Paint')
  await page.getByLabel('Move to column').selectOption('Doing')
  const moved = ['Paint', 'Wax', 'Oil', 'Dry']
  await expect(titlesIn(column(page, 'Doing'))).toHaveText(moved)
  await select('Paint', 'Wax')
  await page.getByRole('button', { name: 'Move to the trash' }).click()
  await expect(titlesIn(column(page, 'Doing'))).toHaveText(['Oil', 'Dry'])
  await page.getByRole('button', { name: 'Undo' }).click()
  await expect(titlesIn(column(page, 'Doing'))).toHaveText(moved)
  await select('Sand', 'Paint')
  await page.getByRole('button', { name: 'Done', exact: true }).click()
  await expect(titlesIn(todo)).toHaveCount(0)
  await expect(column(page, 'Done').getByRole('checkbox')).toHaveCount(2)
})
