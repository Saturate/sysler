import { expect, test } from '@playwright/test'
import { bearerOf, boardWith, openSettings, signIn, submit } from './people'

const PICTURE = crypto.randomUUID()
const ONE_PIXEL = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='

test.use({ serviceWorkers: 'block' })

test('a card shows the picture of the one who does the task', async ({ page, request }) => {
  await page.route('**/v1/people', async (route) => {
    const response = await route.fetch()
    const people = (await response.text()).replaceAll(/"picture":null/g, `"picture":"${PICTURE}"`)
    await route.fulfill({ response, body: people })
  })
  await page.route(`**/v1/pictures/${PICTURE}`, (route) =>
    route.fulfill({ contentType: 'image/png', body: Buffer.from(ONE_PIXEL, 'base64') }),
  )
  await signIn(page, 'allan')
  const authorization = await bearerOf(page)
  const me: unknown = await (await request.get('/v1/me', { headers: { authorization } })).json()
  if (typeof me !== 'object' || me === null || !('id' in me)) throw new Error('nobody is signed in')
  const board = await boardWith(request, authorization, ['Paint'])
  await submit(request, authorization, { type: 'set_assignee', task: board.task('Paint'), user: String(me.id), assigned: true })

  await openSettings(page)
  await page.getByRole('radio', { name: 'Clementine' }).check()
  await page.goto(`/#/board/${board.project}`)
  await page.reload()
  const face = page.locator('.task', { hasText: 'Paint' }).locator('.face img')
  await expect(face).toBeVisible()
  await expect.poll(() => face.evaluate((image) => image instanceof HTMLImageElement && image.naturalWidth)).toBe(1)
  await expect(page.locator('.task', { hasText: 'Paint' })).toContainText('for you')
})
