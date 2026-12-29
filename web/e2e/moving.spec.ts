import { type APIRequestContext, expect, type Locator, type Page, test } from '@playwright/test'
import { bearerOf, boardWith, signIn, submit } from './people'

const ZONE = 'Europe/Copenhagen'
const A_SHORT_PAUSE_MS = 50

function dayFromNow(days: number): string {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: ZONE }).format(Date.now() + days * 86_400_000)
}

async function untilNothingMoves(page: Page): Promise<void> {
  await expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0)
}

async function middleOf(target: Locator): Promise<{ x: number; y: number }> {
  await untilNothingMoves(target.page())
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

async function pickUp(page: Page, what: Locator, over: Locator): Promise<void> {
  const [start, end] = [await middleOf(what), await middleOf(over)]
  await page.mouse.move(start.x, start.y)
  await page.mouse.down()
  await page.mouse.move(start.x + 20, start.y + 10, { steps: 4 })
  await page.mouse.move(end.x, end.y, { steps: 12 })
  await page.mouse.move(end.x + 1, end.y + 2, { steps: 2 })
}

async function pickUpWithKeys(page: Page, handle: Locator, spoken: string): Promise<void> {
  await expect(handle, 'a screen reader can hear it').toHaveAttribute('aria-describedby')
  await handle.focus()
  await page.keyboard.press('Space')
  await expect(page.getByText(spoken)).toBeAttached()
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

  await pickUpWithKeys(page, page.getByRole('button', { name: `Drag ${title}` }), `Picked up ${title}.`)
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
    await pickUpWithKeys(page, page.getByRole('button', { name: `Drag ${title}` }), `Picked up ${title}.`)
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

test('an arrow key reaches the next column when the board has to scroll to it', async ({ page, request }) => {
  await page.setViewportSize({ width: 393, height: 659 })
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  await pickUpWithKeys(page, page.getByRole('button', { name: 'Drag Paint' }), 'Picked up Paint.')
  for (const name of ['Doing', 'Done']) {
    await page.waitForTimeout(A_SHORT_PAUSE_MS)
    await page.keyboard.press('ArrowRight')
    await expect(column(page, name)).toHaveClass(/\bover\b/)
  }
  await page.keyboard.press('Space')
  await expect(column(page, 'Done').getByRole('checkbox', { name: 'Paint' })).toBeChecked()
})

test('escape puts a card back', async ({ page, request }) => {
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint', 'Sand'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  await pickUpWithKeys(page, page.getByRole('button', { name: 'Drag Paint' }), 'Picked up Paint.')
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

const WATCHED_MS = 900

function placesOf(card: Locator): Promise<readonly { readonly x: number; readonly y: number }[]> {
  return card.evaluate(async (element, watchedMs) => {
    const places: { x: number; y: number }[] = []
    const start = performance.now()
    while (performance.now() - start < watchedMs) {
      const { x, y } = element.getBoundingClientRect()
      places.push({ x, y })
      await new Promise(requestAnimationFrame)
    }
    return places
  }, WATCHED_MS)
}

async function updatesThatCanWait(page: Page): Promise<(lateMs: number) => Promise<void>> {
  await page.addInitScript(() => {
    const RealChannel = MessageChannel
    window.MessageChannel = class extends RealChannel {
      constructor() {
        super()
        const send = this.port2.postMessage.bind(this.port2)
        this.port2.postMessage = (message: unknown) => {
          const lateMs = Number(document.documentElement.dataset['lateMs'] ?? 0)
          if (lateMs === 0) send(message)
          else setTimeout(send, lateMs, message)
        }
      }
    }
  })
  return (lateMs) =>
    page.evaluate((ms) => {
      document.documentElement.dataset['lateMs'] = String(ms)
    }, lateMs)
}

for (const { device, lateMs } of [
  { device: 'a fast device', lateMs: 0 },
  { device: 'a device too busy for updates that can wait', lateMs: 60 },
]) {
  test(`the other cards make room, and do not jump when the card is dropped on ${device}`, async ({ page, request }) => {
    const delayUpdatesThatCanWait = await updatesThatCanWait(page)
    await page.setViewportSize({ width: 1280, height: 800 })
    await signIn(page, 'allan')
    const board = await boardWith(request, await bearerOf(page), ['Paint', 'Sand', 'Wax'])
    await page.goto(`/#/board/${board.project}`)
    await page.reload()
    const card = (title: string) =>
      page.locator('.task:not([data-dnd-placeholder])').filter({ has: page.getByRole('link', { name: title, exact: true }) })
    await expect(card('Wax')).toBeVisible()
    await untilNothingMoves(page)
    const topOf = async (title: string) => (await card(title).boundingBox())?.y ?? 0
    const [first, second, third] = [await topOf('Paint'), await topOf('Sand'), await topOf('Wax')]

    await pickUp(page, card('Wax'), card('Paint'))
    await expect.poll(() => topOf('Paint')).toBeCloseTo(second, 0)
    await expect.poll(() => topOf('Sand')).toBeCloseTo(third, 0)

    const watched = Promise.all([placesOf(card('Paint')), placesOf(card('Wax'))])
    await delayUpdatesThatCanWait(lateMs)
    await page.mouse.up()
    await expect(titlesIn(column(page, 'To do'))).toHaveText(['Wax', 'Paint', 'Sand'])
    const [neighbour, dropped] = await watched
    const strayed = neighbour.map(({ y }) => Math.round((y - second) * 10) / 10)
    const trail = strayed.filter((offset, frame) => offset !== strayed[frame - 1]).join(', ')
    expect(Math.max(...strayed.map(Math.abs)), `the neighbour stays put, and was off by ${trail}`).toBeLessThan(2)
    expect(Math.max(...dropped.map(({ y }) => y)), 'it does not go back to where it came from').toBeLessThan(second)
    expect(await topOf('Wax')).toBeCloseTo(first, 0)
    await expect(page.locator('[data-dnd-dragging], [data-dnd-placeholder]')).toHaveCount(0)
  })
}

test('a column moves with the mouse and with the keyboard', async ({ page, request }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint', 'Sand'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  const names = page.locator('.board > .column:not([data-dnd-placeholder])')
  const expectOrder = async (...order: readonly string[]) => {
    await expect.poll(() => names.evaluateAll((all) => all.map((one) => one.getAttribute('aria-label')))).toEqual(order)
  }
  await expectOrder('To do', 'Doing', 'Done')

  await pickUp(page, column(page, 'To do').getByRole('heading'), column(page, 'Doing').getByRole('heading'))
  await expect(names.nth(1)).toHaveClass(/after/)
  await page.mouse.up()
  await expectOrder('Doing', 'To do', 'Done')
  await untilNothingMoves(page)
  await expect(titlesIn(column(page, 'To do'))).toHaveText(['Paint', 'Sand'])

  await pickUpWithKeys(page, page.getByRole('button', { name: 'Drag the column Done' }), 'Picked up Done.')
  await page.keyboard.press('ArrowLeft')
  await expect(page.locator('.column.before')).toHaveCount(1)
  await page.keyboard.press('Space')
  await expectOrder('Doing', 'Done', 'To do')
  await untilNothingMoves(page)
  await page.reload()
  await expectOrder('Doing', 'Done', 'To do')
})

const stepsOf = (page: Page) =>
  page.locator('.steps li:not([data-dnd-placeholder]) textarea').evaluateAll((all) =>
    all.map((one) => (one instanceof HTMLTextAreaElement ? one.value : '')),
  )

const stepWith = (page: Page, text: string) =>
  page
    .locator('.steps li:not([data-dnd-placeholder])')
    .filter({ has: page.getByRole('button', { name: `Drag ${text}` }) })

async function openChecklist(page: Page, request: APIRequestContext, steps: readonly string[]): Promise<void> {
  const authorization = await bearerOf(page)
  const board = await boardWith(request, authorization, ['Clean the filter'])
  const task = board.task('Clean the filter')
  for (const text of steps) {
    await submit(request, authorization, { type: 'add_checklist_item', task, item: crypto.randomUUID(), text })
  }
  await page.goto(`/#/task/${task}`)
  await page.reload()
  await expect.poll(() => stepsOf(page)).toEqual(steps)
}

test('a checklist item moves with the mouse and the keyboard, and undo puts it back', async ({ page, request }) => {
  await signIn(page, 'allan')
  await openChecklist(page, request, ['Unplug', 'Rinse', 'Dry'])
  const grabber = (text: string) => page.getByRole('button', { name: `Drag ${text}` })

  await pickUp(page, grabber('Dry'), grabber('Unplug'))
  await expect(stepWith(page, 'Unplug')).toHaveClass(/before/)
  await page.mouse.up()
  await expect.poll(() => stepsOf(page)).toEqual(['Dry', 'Unplug', 'Rinse'])
  await untilNothingMoves(page)

  await pickUpWithKeys(page, grabber('Dry'), 'Picked up Dry.')
  await page.keyboard.press('ArrowDown')
  await expect(stepWith(page, 'Unplug')).toHaveClass(/after/)
  await page.keyboard.press('Space')
  await expect.poll(() => stepsOf(page)).toEqual(['Unplug', 'Dry', 'Rinse'])
  await untilNothingMoves(page)
  await page.reload()
  await expect.poll(() => stepsOf(page)).toEqual(['Unplug', 'Dry', 'Rinse'])

  await pickUp(page, grabber('Unplug'), grabber('Rinse'))
  await expect(stepWith(page, 'Rinse')).toHaveClass(/after/)
  await page.mouse.up()
  await expect.poll(() => stepsOf(page)).toEqual(['Dry', 'Rinse', 'Unplug'])
  await page.getByRole('button', { name: 'Undo' }).click()
  await expect.poll(() => stepsOf(page)).toEqual(['Unplug', 'Dry', 'Rinse'])
})

test('a checklist item follows a finger at once', async ({ browser, browserName, request }) => {
  test.skip(browserName !== 'chromium', 'only Chromium lets a test move a finger')
  const context = await browser.newContext({ hasTouch: true, viewport: { width: 390, height: 800 } })
  const page = await context.newPage()
  await signIn(page, 'allan')
  await openChecklist(page, request, ['Unplug', 'Rinse', 'Dry'])
  const finger = await context.newCDPSession(page)
  const start = await middleOf(page.getByRole('button', { name: 'Drag Dry' }))
  const end = await middleOf(page.getByRole('button', { name: 'Drag Unplug' }))
  await finger.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [start] })
  for (let step = 1; step <= 12; step += 1) {
    const y = start.y + ((end.y - start.y) * step) / 12
    await finger.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: start.x, y }] })
  }
  await expect(stepWith(page, 'Unplug')).toHaveClass(/before/)
  await finger.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
  await expect.poll(() => stepsOf(page)).toEqual(['Dry', 'Unplug', 'Rinse'])
  await context.close()
})

test('a task opens from its card and goes back into it', async ({ page, request }) => {
  await signIn(page, 'allan')
  const board = await boardWith(request, await bearerOf(page), ['Paint'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  await untilNothingMoves(page)
  const names = () =>
    page.evaluate(() =>
      document.getAnimations().flatMap(({ effect }) => (effect instanceof KeyframeEffect ? [effect.pseudoElement ?? ''] : [])),
    )
  await page.getByRole('link', { name: 'Paint' }).click()
  await expect.poll(names, { intervals: [10] }).toContain('::view-transition-group(opened-task)')
  await expect(page.getByRole('textbox', { name: 'Title' })).toHaveValue('Paint')
  await untilNothingMoves(page)
  await page.goBack()
  await expect(page.getByRole('link', { name: 'Paint' })).toBeVisible()
  await untilNothingMoves(page)
  expect(await page.locator('.name').evaluateAll((all) => all.map((one) => one.getAttribute('style') ?? '').join(''))).toBe('')
})

test('a task made somewhere else shows up by itself, within seconds', async ({ page, request }) => {
  await signIn(page, 'allan')
  const authorization = await bearerOf(page)
  const board = await boardWith(request, authorization, ['Paint'])
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  await expect(titlesIn(column(page, 'To do'))).toHaveText(['Paint'])
  await submit(request, authorization, { type: 'set_title', task: board.task('Paint'), title: { seen: 'Paint', to: 'Paint the hall' } })
  await expect(titlesIn(column(page, 'To do'))).toHaveText(['Paint the hall'], { timeout: 8000 })
})
