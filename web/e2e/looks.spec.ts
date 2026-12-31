import { type APIRequestContext, expect, type Page, test } from '@playwright/test'
import { bearerOf, boardWith, signIn, submit, taskDueToday } from './people'

const LOOKS = ['freesia light', 'freesia dark', 'clementine light', 'clementine dark']
const DESK = { width: 1240, height: 860 }
const PHONE = { width: 390, height: 844 }
const LEAST_FOR_TEXT = 4.5
const LEAST_FOR_SHAPES = 3
const ZONE = 'Europe/Copenhagen'

test.use({ serviceWorkers: 'block' })

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
})

function dayFromNow(days: number): string {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: ZONE }).format(Date.now() + days * 86_400_000)
}

async function withAnEventOnTheCalendar(page: Page): Promise<void> {
  const at = (time: string) => ({ date: dayFromNow(0), time })
  const names = ['Work', 'Yours', 'Family', 'Club', 'School', 'Choir', 'Garden', 'Travel']
  const calendars = names.map((name) => ({ id: crypto.randomUUID(), name, owner: 'u', shared: true }))
  const events = calendars.map(({ id, name }, hour) => ({
    calendar: id,
    title: `${name} meeting`,
    is_private: false,
    starts: at(`${String(hour + 8).padStart(2, '0')}:00`),
    ends: at(`${String(hour + 8).padStart(2, '0')}:50`),
  }))
  const allDay = { ...events[0], starts: { date: dayFromNow(0) }, ends: { date: dayFromNow(1) } }
  await page.route('**/v1/events*', (route) =>
    route.fulfill({ json: { calendars, incomplete: [], events: [allDay, ...events] } }),
  )
}

async function keepNtfyOn(page: Page): Promise<void> {
  await page.route('**/v1/me/reminders', async (route) => {
    const response = await route.fetch()
    await route.fulfill({ response, body: (await response.text()).replace('"on":false', '"on":true') })
  })
}

interface Home {
  readonly task: string
  readonly title: string
  readonly places: readonly string[]
}

async function household(page: Page, request: APIRequestContext): Promise<Home> {
  await withAnEventOnTheCalendar(page)
  await keepNtfyOn(page)
  await signIn(page, 'partner')
  const authorization = await bearerOf(page)
  const seen = null
  const late = await taskDueToday(request, authorization, 'Call the plumber')
  const due = { date: dayFromNow(-2), time: null, zone: ZONE }
  await submit(request, authorization, { type: 'set_due', task: late, applies_to: 'this_occurrence', due: { seen, to: due } })
  await submit(request, authorization, { type: 'set_priority', task: late, priority: { seen: 'normal', to: 'high' } })
  const done = await taskDueToday(request, authorization, 'Take out the bins')
  await submit(request, authorization, { type: 'complete_task', task: done, completed_at: new Date().toISOString() })
  const title = `Plan the menu ${crypto.randomUUID().slice(0, 8)}`
  const task = await taskDueToday(request, authorization, title)
  for (const text of ['Starter', 'Dessert']) {
    await submit(request, authorization, { type: 'add_checklist_item', task, item: crypto.randomUUID(), text })
  }
  const board = await boardWith(request, authorization, ['Paint', 'Sand'])
  await page.reload()
  await expect(page.getByRole('checkbox', { name: title })).toBeVisible()
  return { task, title, places: ['', 'week', 'month', 'search', `board/${board.project}`, `project/${board.project}`, 'settings', `task/${task}`] }
}

async function wear(page: Page, look: string): Promise<void> {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  const theme = look.split(' ')[0] ?? ''
  await page.route('**/v1/me', async (route) => {
    const response = await route.fetch()
    const body = (await response.text()).replace(/"theme":(null|"\w+")/, `"theme":"${theme}"`)
    await route.fulfill({ response, body })
  })
  await page.evaluate((chosen) => {
    localStorage.setItem('sysler-look', chosen)
  }, look)
  const asked = page.waitForResponse('**/v1/me')
  await page.reload()
  await asked
  await expect(page.locator('.app')).toHaveAttribute('data-theme', theme)
  await page.evaluate(() => document.fonts.ready)
}

async function hardToRead(page: Page, leastForText: number, leastForShapes: number): Promise<string[]> {
  return page.evaluate(
    ([textLimit, shapeLimit]) => {
      const canvas = document.createElement('canvas')
      const paint = canvas.getContext('2d', { willReadFrequently: true })
      if (paint === null) throw new Error('nothing to paint on')
      const painted = (colours: readonly string[]): readonly number[] => {
        paint.clearRect(0, 0, 1, 1)
        for (const colour of colours) {
          paint.fillStyle = colour
          paint.fillRect(0, 0, 1, 1)
        }
        return [...paint.getImageData(0, 0, 1, 1).data]
      }
      const light = (colour: readonly number[]) => {
        const [red = 0, green = 0, blue = 0] = colour.map((part) => {
          const share = part / 255
          return share <= 0.04045 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4
        })
        return 0.2126 * red + 0.7152 * green + 0.0722 * blue
      }
      const behind = (element: Element): string[] => {
        const layers: string[] = []
        for (let at: Element | null = element; at !== null; at = at.parentElement) {
          layers.unshift(getComputedStyle(at).backgroundColor)
        }
        return ['white', ...layers]
      }
      const ratio = (front: string, back: readonly string[]) => {
        const [one, other] = [light(painted([...back, front])), light(painted(back))]
        return (Math.max(one, other) + 0.05) / (Math.min(one, other) + 0.05)
      }
      const problems = new Set<string>()
      const check = (name: string, front: string, element: Element, limit: number) => {
        const found = ratio(front, behind(element))
        if (found < limit) problems.add(`${name}: ${found.toFixed(2)}`)
      }
      for (const element of document.querySelectorAll('.app *')) {
        if (!element.checkVisibility({ visibilityProperty: true }) || element.matches(':disabled')) continue
        const { color } = getComputedStyle(element)
        const text = [...element.childNodes].filter((node) => node.nodeType === Node.TEXT_NODE).map((node) => node.nodeValue)
        const written = text.join('').trim()
        const isMeantToHide = element.closest('.moving') !== null
        if (written !== '' && !isMeantToHide && !element.checkVisibility({ opacityProperty: true })) {
          problems.add(`“${written.slice(0, 30)}” is see-through`)
        }
        if (written !== '') check(`“${written.slice(0, 30)}” in ${element.className || element.tagName}`, color, element, textLimit)
        if (element.matches('input, textarea, select')) check(`field ${element.className}`, color, element, textLimit)
        if (element.matches('[placeholder]')) {
          check(`placeholder ${element.className}`, getComputedStyle(element, '::placeholder').color, element, textLimit)
        }
        if (element.matches('.tick[aria-checked=false]')) {
          const { borderTopWidth, borderTopColor } = getComputedStyle(element)
          const edge = borderTopWidth === '0px' ? color : borderTopColor
          check('tick', edge, element.parentElement ?? element, shapeLimit)
        }
      }
      return [...problems]
    },
    [leastForText, leastForShapes] as const,
  )
}

async function controls(page: Page, ownTask: string): Promise<string[]> {
  return page.evaluate((title) =>
    [...document.querySelectorAll('a, button, input, select, textarea')]
      .filter((element) => element.checkVisibility())
      .filter((element) => element.getAttribute('href')?.startsWith('#/board/') !== true)
      .filter((element) => element.closest('li.task, li.entry')?.textContent.includes(title) ?? true)
      .map((element) => `${element.tagName} ${element.getAttribute('aria-label') ?? element.textContent}`),
    ownTask,
  )
}

const TITLES: Readonly<Record<string, RegExp>> = {
  '': /^Today, Sysler$/,
  week: /^This week, Sysler$/,
  month: /^\w+ \d{4}, Sysler$/,
  search: /^Search, Sysler$/,
  board: /^Board \w+, Sysler$/,
  project: /^Board \w+, settings, Sysler$/,
  settings: /^Settings, Sysler$/,
  task: /^Plan the menu \w+, Sysler$/,
}

async function open(page: Page, place: string): Promise<void> {
  await page.goto(`/#/${place}`)
  await expect(page).toHaveTitle(TITLES[place.split('/')[0] ?? ''] ?? '')
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible()
  if (place === 'settings') {
    await expect(page.getByText('subscribe to the topic')).toBeVisible()
    await expect(page.getByRole('button', { name: 'Make a password' })).toBeVisible()
  }
}

for (const [size, viewport] of Object.entries({ desk: DESK, phone: PHONE })) {
  test(`every theme is readable and offers the same things on a ${size}`, async ({ page, request }) => {
    test.setTimeout(60_000)
    const { title, places } = await household(page, request)
    await page.setViewportSize(viewport)
    const offered = new Map<string, string[]>()
    for (const look of LOOKS) {
      await wear(page, look)
      for (const place of places) {
        await open(page, place)
        const where = `${look} /${place.split('/')[0] ?? ''}`
        if (place === 'settings') await expect(page.getByRole('button', { name: 'Add the calendar' })).toBeVisible()
        if (place === '') {
          await expect(page.getByText('Choir meeting').last()).toBeVisible()
          await page.getByLabel('Add a task').fill('call Mum friday !high #new')
        }
        expect.soft(await hardToRead(page, LEAST_FOR_TEXT, LEAST_FOR_SHAPES), where).toEqual([])
        const offers = await controls(page, title)
        expect(offers.length, where).toBeGreaterThan(5)
        expect.soft(offers, where).toEqual(offered.get(place) ?? offers)
        offered.set(place, offers)
        const overflow = await page.evaluate(() =>
          Math.max(...[document.documentElement, ...document.querySelectorAll('.app')].map((one) => one.scrollWidth - one.clientWidth)),
        )
        expect.soft(overflow, `${where} is wider than the screen`).toBeLessThanOrEqual(0)
      }
    }
  })
}

for (const [size, viewport] of Object.entries({ desk: DESK, 'smaller desk': { width: 1024, height: 768 }, phone: PHONE })) {
  test(`the freesia keeps its size and place from screen to screen on a ${size}`, async ({ page, request }) => {
    const { places } = await household(page, request)
    await page.setViewportSize(viewport)
    await wear(page, 'freesia light')
    const seen = new Map<string, readonly number[]>()
    for (const place of places.filter((one) => !one.startsWith('task/'))) {
      await open(page, place)
      const { x, y, width, height } = (await page.locator('.plant').boundingBox()) ?? { x: 0, y: 0, width: 0, height: 0 }
      seen.set(place.split('/')[0] ?? '', [x, y, width, height].map(Math.round))
    }
    const today = seen.get('') ?? []
    expect(today[2]).toBeGreaterThan(100)
    expect(Object.fromEntries(seen)).toEqual(Object.fromEntries([...seen.keys()].map((place) => [place, today])))
  })
}

const SCREENS_TO_START_ON = {
  desk: DESK,
  phone: PHONE,
  'small phone': { width: 320, height: 568 },
  'phone on its side': { width: 844, height: 390 },
}

for (const [size, viewport] of Object.entries(SCREENS_TO_START_ON)) {
  test(`the start screen can be read and used without scrolling on a ${size}`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await page.goto('/')
    for (const look of LOOKS) {
      await page.evaluate((chosen) => {
        localStorage.setItem('sysler-look', chosen)
      }, look)
      await page.reload()
      await expect(page.getByRole('heading', { name: 'Sysler' })).toBeVisible()
      await expect(page.getByRole('button', { name: 'Sign in' })).toBeInViewport({ ratio: 1 })
      await page.evaluate(() => document.fonts.ready)
      expect.soft(await hardToRead(page, LEAST_FOR_TEXT, LEAST_FOR_SHAPES), look).toEqual([])
      const hidden = await page.locator('.app').evaluate((app) => [app.scrollWidth - app.clientWidth, app.scrollHeight - app.clientHeight])
      expect.soft(hidden, `${look} needs no scrolling`).toEqual([0, 0])
      const covered = await page.evaluate(() => {
        const picture = document.querySelector('.picture')?.getBoundingClientRect()
        const button = document.querySelector('.greeting button')?.getBoundingClientRect()
        if (picture === undefined || button === undefined) return true
        return button.right > picture.left && button.left < picture.right && button.bottom > picture.top && button.top < picture.bottom
      })
      expect.soft(covered, `${look}: the picture stays clear of the button`).toBe(false)
    }
  })
}

test('the freesia grows, and does not appear all at once', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByRole('button', { name: 'Sign in' })).toBeVisible()
  const shapes = await page.locator('.plant').evaluate((plant) => {
    const [growing] = plant.getAnimations()
    if (growing === undefined) return []
    growing.pause()
    return [0, 100, 200, 400].map((time) => {
      growing.currentTime = time
      return getComputedStyle(plant).clipPath
    })
  })
  expect(new Set(shapes).size).toBe(4)
})

test('the start screen still works with text twice as large on a phone', async ({ page }) => {
  await page.setViewportSize(PHONE)
  await page.goto('/')
  for (const look of LOOKS) {
    await page.evaluate((chosen) => {
      localStorage.setItem('sysler-look', chosen)
      document.documentElement.style.fontSize = ''
    }, look)
    await page.reload()
    await page.evaluate(() => {
      document.documentElement.style.fontSize = '200%'
    })
    const button = page.getByRole('button', { name: 'Sign in' })
    await button.scrollIntoViewIfNeeded()
    await expect(button).toBeInViewport({ ratio: 1 })
    const tooWide = await page.locator('.app').evaluate((app) => app.scrollWidth - app.clientWidth)
    expect.soft(tooWide, look).toBeLessThanOrEqual(0)
  }
})

test('the whole app works with a keyboard, and shows where you are', async ({ page, request, browserName }) => {
  const { task, title } = await household(page, request)
  const next = browserName === 'webkit' ? 'Alt+Tab' : 'Tab'
  for (const look of ['freesia light', 'clementine light']) {
    await wear(page, look)
    await page.goto(`/#/task/${task}`)
    await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible()
    const offered = new Set(await controls(page, title))
    const reached = new Set<string>()
    const enoughToGoAround = 2 * (await page.locator('a, button, input, select, textarea').count())
    const isAllReached = () => [...offered].every((name) => reached.has(name))
    for (let presses = 0; presses < enoughToGoAround && !isAllReached(); presses += 1) {
      await page.keyboard.press(next)
      const at = await page.evaluate(() => {
        const element = document.activeElement
        if (element === null || element === document.body) return undefined
        const { outlineStyle, outlineWidth } = getComputedStyle(element)
        return {
          name: `${element.tagName} ${element.getAttribute('aria-label') ?? element.textContent}`,
          isShown: outlineStyle !== 'none' && outlineWidth !== '0px',
        }
      })
      if (at === undefined) continue
      reached.add(at.name)
      expect.soft(at.isShown, `${look}: ${at.name} shows that it has the focus`).toBe(true)
    }
    expect.soft([...offered].filter((name) => !reached.has(name)), look).toEqual([])
  }
  await page.goto('/#/')
  const box = page.getByRole('checkbox', { name: title })
  await box.focus()
  await page.keyboard.press('Space')
  await expect(box).toBeChecked()
  await expect(box).toBeFocused()
  await page.keyboard.press('Space')
  await expect(box).not.toBeChecked()
})

test('text twice as large still fits a phone', async ({ page, request }) => {
  const { places } = await household(page, request)
  await page.setViewportSize(PHONE)
  for (const look of ['freesia light', 'clementine light']) {
    await wear(page, look)
    for (const place of places) {
      await open(page, place)
      const size = () => page.evaluate(() => parseFloat(getComputedStyle(document.querySelector('.app') ?? document.body).fontSize))
      const usual = await size()
      await page.evaluate(() => {
        document.documentElement.style.fontSize = '200%'
      })
      expect(await size()).toBeCloseTo(2 * usual)
      const outside = await page.evaluate(() =>
        [...document.querySelectorAll('main *')]
          .filter((element) => element.checkVisibility() && element.closest('svg, .hours, .plant, .bar2, .days, .board, .switch') === null)
          .filter((element) => element.getBoundingClientRect().right > innerWidth + 1)
          .map((element) => `${element.tagName}.${element.className}`),
      )
      expect.soft(outside, `${look} /${place.split('/')[0] ?? ''}`).toEqual([])
      await page.evaluate(() => {
        document.documentElement.style.fontSize = ''
      })
    }
  }
})

for (const look of ['freesia light', 'clementine light']) {
  test(`${look}: nothing moves for someone who asked for less motion`, async ({ page, request }) => {
    const { title } = await household(page, request)
    await wear(page, look)
    await page.emulateMedia({ reducedMotion: 'no-preference' })
    const box = page.getByRole('checkbox', { name: title })
    const moving = () => page.evaluate(() => document.getAnimations().length)
    await box.click()
    await expect.poll(moving).toBeGreaterThan(0)
    await box.click()
    await expect(box).not.toBeChecked()
    await expect.poll(moving).toBe(0)
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await box.click()
    await expect(box).toBeChecked()
    expect(await moving()).toBe(0)
  })
}

test('a menu with many projects does not make the page wider than the screen', async ({ page, request }) => {
  await household(page, request)
  await page.setViewportSize(DESK)
  for (const look of ['freesia light', 'clementine light']) {
    await wear(page, look)
    await page.goto('/#/board')
    const settings = page.getByRole('navigation').first().getByRole('link', { name: 'Settings' })
    await expect(settings).toBeVisible()
    await settings.evaluate((link) => {
      for (let more = 0; more < 20; more += 1) link.before(Object.assign(document.createElement('a'), { href: '#/', textContent: 'A long project name' }))
    })
    const right = await page.locator('main').evaluate((main) => main.getBoundingClientRect().right)
    expect.soft(right, look).toBeLessThanOrEqual(DESK.width)
    await settings.click()
    await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
  }
})

test('a title is not cut off when the window gets narrower or the theme arrives late', async ({ page, request }) => {
  await page.setViewportSize(DESK)
  const { task, title } = await household(page, request)
  await wear(page, 'freesia light')
  await page.goto(`/#/task/${task}`)
  const box = page.getByRole('textbox', { name: 'Title' })
  await expect(box).toHaveValue(title)
  const hidden = () => box.evaluate((one) => one.scrollHeight - one.clientHeight)
  const height = () => box.evaluate((one) => one.clientHeight)
  await expect.poll(hidden).toBeLessThanOrEqual(0)
  const onOneLine = await height()
  await page.setViewportSize(PHONE)
  await expect.poll(hidden).toBeLessThanOrEqual(0)
  expect(await height()).toBeGreaterThan(onOneLine)

  await page.route('**/v1/me', async (route) => {
    await box.waitFor()
    await route.fallback()
  })
  await page.evaluate(() => {
    localStorage.setItem('sysler-look', 'clementine light')
  })
  await page.reload()
  await expect(page.locator('.app')).toHaveAttribute('data-theme', 'freesia')
  await expect.poll(hidden).toBeLessThanOrEqual(0)
})

async function swipeUp(page: Page, from: { readonly x: number; readonly y: number }): Promise<void> {
  const finger = await page.context().newCDPSession(page)
  const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', touchPoints: { x: number; y: number }[]) =>
    finger.send('Input.dispatchTouchEvent', { type, touchPoints })
  await touch('touchStart', [from])
  for (let step = 1; step <= 12; step += 1) await touch('touchMove', [{ x: from.x, y: from.y - step * 20 }])
  await touch('touchEnd', [])
  await finger.detach()
}

for (const theme of ['freesia', 'clementine']) {
  test(`a finger scrolls every screen on a phone, also from the corner of a card, in ${theme}`, async ({
    browser,
    browserName,
    request,
  }) => {
    test.skip(browserName !== 'chromium', 'only Chromium lets a test move a finger')
    const context = await browser.newContext({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 380 } })
    const page = await context.newPage()
    const { places } = await household(page, request)
    await wear(page, `${theme} light`)
    const title = page.locator('main h1').first()
    const topOf = async () => (await title.boundingBox())?.y ?? 0
    for (const place of places.filter((one) => one !== 'search')) {
      await page.goto(`/#/${place}`)
      await page.reload()
      await expect(title).toBeVisible()
      const top = await topOf()
      await swipeUp(page, { x: 150, y: 310 })
      await expect.poll(async () => top - (await topOf()), `"/${place}" scrolls`).toBeGreaterThan(40)
      if (!place.startsWith('board')) continue
      await page.reload()
      await expect(title).toBeVisible()
      const corner = await page.getByRole('button', { name: 'Drag Paint' }).boundingBox()
      if (corner === null) throw new Error('the card has no handle')
      await swipeUp(page, { x: corner.x + corner.width / 2, y: corner.y + corner.height / 2 })
      await expect.poll(async () => top - (await topOf()), 'the corner of a card scrolls').toBeGreaterThan(40)
    }
    await page.unrouteAll({ behavior: 'ignoreErrors' })
    await context.close()
  })
}

for (const look of ['freesia light', 'clementine light']) {
  test(`${look}: a long name stays inside its card`, async ({ page, request }) => {
    await signIn(page, 'partner')
    const authorization = await bearerOf(page)
    const [project, task] = [crypto.randomUUID(), crypto.randomUUID()]
    const title = `Mow the lawn ${task.slice(0, 8)}`
    await submit(request, authorization, { type: 'create_project', project, name: 'The summer house in Blokhus with everybody' })
    await submit(request, authorization, { type: 'create_task', task, project, title })
    const due = { date: dayFromNow(0), time: '12:00:00', zone: ZONE }
    await submit(request, authorization, { type: 'set_due', task, applies_to: 'this_occurrence', due: { seen: null, to: due } })
    await wear(page, look)
    await page.goto('/#/week')
    const card = page.locator('.day .task', { hasText: title })
    await expect(card).toContainText('Blokhus')
    const outside = await card.evaluate((one) => {
      const words = document.createRange()
      words.selectNodeContents(one.querySelector('.meta') ?? one)
      return words.getBoundingClientRect().right - one.getBoundingClientRect().right
    })
    expect(outside).toBeLessThanOrEqual(0)
  })

  test(`${look}: a heading in a note belongs to the text below it`, async ({ page, request }) => {
    await signIn(page, 'partner')
    const authorization = await bearerOf(page)
    const task = await taskDueToday(request, authorization, 'Weekly meeting')
    await wear(page, look)
    await page.goto(`/#/task/${task}`)
    await page.getByRole('button', { name: 'Write a note' }).click()
    await page.getByRole('textbox', { name: 'Text of the note' }).fill('Before\n\n## The week ahead\n\n- Look at the calendar')
    await page.getByRole('button', { name: 'Save' }).click()
    const edges = (role: 'heading' | 'list' | 'paragraph') =>
      page.locator('.prose').getByRole(role).evaluate((one) => {
        const { top, bottom } = one.getBoundingClientRect()
        return { top, bottom }
      })
    const [before, heading, list] = [await edges('paragraph'), await edges('heading'), await edges('list')]
    expect(heading.top - before.bottom).toBeGreaterThan(1.5 * (list.top - heading.bottom))
  })
}

const DETAILS = ['Due', 'Repeat', 'Reminder', 'Who', 'Project', 'Priority', 'Labels']

for (const [size, viewport] of Object.entries({ desk: DESK, phone: PHONE })) {
  test(`every detail of a task opens where it can be read and used on a ${size}`, async ({ page, request }) => {
    test.setTimeout(60_000)
    const { task } = await household(page, request)
    await page.setViewportSize(viewport)
    for (const look of LOOKS) {
      await wear(page, look)
      await page.goto(`/#/task/${task}`)
      const details = page.getByRole('list', { name: 'Details' })
      await expect(details).toBeVisible()
      const more = page.getByRole('button', { name: '+ More' })
      if (await more.isVisible()) await more.click()
      for (const name of DETAILS) {
        await details.getByRole('button', { name: new RegExp(`^${name} `) }).click()
        const panel = page.getByRole('dialog', { name })
        await expect.soft(panel, `${look} ${name}`).toBeInViewport({ ratio: 0.99 })
        expect.soft(await hardToRead(page, LEAST_FOR_TEXT, LEAST_FOR_SHAPES), `${look} ${name}`).toEqual([])
        const cut = await panel.evaluate((one) => one.scrollWidth - one.clientWidth)
        expect.soft(cut, `${look} ${name} is not wider than its panel`).toBeLessThanOrEqual(0)
        await page.keyboard.press('Escape')
        await expect(panel).toBeHidden()
      }
    }
  })
}

test('the details of a task are beside a long note on a computer and above it on a phone', async ({ page, request }) => {
  const { task } = await household(page, request)
  const top = (place: string) => page.locator(place).evaluate((one) => one.getBoundingClientRect().top)
  for (const look of ['freesia light', 'clementine light']) {
    await page.setViewportSize(DESK)
    await wear(page, look)
    await page.goto(`/#/task/${task}`)
    await expect(page.getByRole('list', { name: 'Details' })).toBeVisible()
    const side = await page.evaluate(() => {
      const [facts, writing] = ['.facts', '.writing'].map((one) => document.querySelector(one)?.getBoundingClientRect())
      return facts !== undefined && writing !== undefined && facts.left >= writing.right
    })
    expect.soft(side, look).toBe(true)
    await page.setViewportSize(PHONE)
    expect.soft(await top('.facts'), look).toBeLessThan(await top('.writing'))
  }
})

test('on a phone a task changes hands without losing the panel, and a press beside it only closes it', async ({ page, request }) => {
  const { task } = await household(page, request)
  await page.setViewportSize(PHONE)
  await wear(page, 'freesia light')
  await page.goto(`/#/task/${task}`)
  await page.getByRole('button', { name: '+ More' }).click()
  await page.getByRole('button', { name: /^Who / }).click()
  const you = page.getByRole('checkbox', { name: 'You' })
  await you.click()
  await expect(you).toBeChecked()
  await page.getByRole('button', { name: 'Close' }).click()
  await page.reload()
  await page.getByRole('button', { name: /^Who You/ }).click()
  await you.click()
  await expect(you).not.toBeChecked()
  const panel = page.getByRole('dialog', { name: 'Who' })
  await expect(panel).toBeVisible()
  const undo = await page.locator('.undo').boundingBox()
  const sheet = await panel.boundingBox()
  expect((undo?.y ?? 0) + (undo?.height ?? 0)).toBeLessThan(sheet?.y ?? 0)
  const tick = page.locator('.headline .tick')
  const { x = 0, y = 0 } = (await tick.boundingBox()) ?? {}
  await page.mouse.click(x + 5, y + 5)
  await expect(panel).toBeHidden()
  await expect(tick).not.toBeChecked()
})

for (const [size, viewport] of Object.entries({ desk: DESK, phone: PHONE })) {
  test(`the buttons of quick add open where they can be read and used on a ${size}`, async ({ page, request }) => {
    test.setTimeout(60_000)
    const { places } = await household(page, request)
    await page.setViewportSize(viewport)
    for (const look of LOOKS) {
      await wear(page, look)
      for (const place of places.filter((one) => one === '' || one === 'week' || one.startsWith('board'))) {
        await open(page, place)
        const adding = page.locator('.adding').first()
        await adding.getByRole('textbox').fill('paint the fence')
        for (const name of ['Due', 'Who', 'Priority']) {
          const where = `${look} /${place.split('/')[0] ?? ''} ${name}`
const button = name === 'Due' ? /^(Date$|Due: )/ : name
          await adding.getByRole('button', { name: button, exact: true }).click()
          const panel = page.getByRole('dialog', { name })
          await expect.soft(panel, where).toBeInViewport({ ratio: 0.99 })
          expect.soft(await hardToRead(page, LEAST_FOR_TEXT, LEAST_FOR_SHAPES), where).toEqual([])
          await page.keyboard.press('Escape')
          await expect(panel).toBeHidden()
        }
      }
    }
  })
}

test('Enter inside a panel of quick add stays in the panel, and Add gives the text field back', async ({ page, request }) => {
  await household(page, request)
  const field = page.getByRole('textbox', { name: 'Add a task' })
  const title = `paint the shed ${crypto.randomUUID().slice(0, 8)}`
  await field.fill(title)
  await page.getByRole('button', { name: 'Who', exact: true }).click()
  await page.getByRole('checkbox', { name: 'You' }).press('Enter')
  await expect(page.getByRole('checkbox', { name: 'You' })).toBeChecked()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /^Due: / }).click()
  await page.getByLabel('Due date').press('Enter')
  await expect(page.getByRole('dialog')).toBeHidden()
  await expect(field).toHaveValue(title)
  await page.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(page.getByRole('checkbox', { name: title })).toBeVisible()
  await expect(field).toBeFocused()
})

test('a title with an emoji is drawn right on top of its text, and is written with the emoji', async ({ page, request }) => {
  const { task, title: before } = await household(page, request)
  const authorization = await bearerOf(page)
  const title = '❤️ Ugemøde om alt det, vi skal nå i den kommende uge, og hvem der henter og bringer 🛒'
  await submit(request, authorization, { type: 'set_title', task, title: { seen: before, to: title } })
  for (const look of ['freesia light', 'clementine light']) {
    await wear(page, look)
    for (const viewport of [DESK, PHONE]) {
      await page.setViewportSize(viewport)
      await page.goto(`/#/task/${task}`)
      const field = page.getByRole('textbox', { name: 'Title' })
      const drawing = page.locator('.headline .over-text')
      const words = await drawing.evaluate((node) => {
        const range = document.createRange()
        range.selectNodeContents(node)
        const { x, bottom } = range.getBoundingClientRect()
        return { x, bottom }
      })
      const box = await field.boundingBox()
      expect(Math.abs(words.x - (box?.x ?? 0)), look).toBeLessThan(8)
      expect(words.bottom, look).toBeLessThanOrEqual((box?.y ?? 0) + (box?.height ?? 0) + 2)
      await field.focus()
      await expect(drawing).toBeHidden()
      await expect(field).toHaveValue(title)
      await field.blur()
    }
  }
})
