import { expect, test } from '@playwright/test'
import { bearerOf, signIn, submit, taskDueToday } from './people'

test('the choice to leave emojis alone stays on this device', async ({ page, request }) => {
  await signIn(page, 'allan')
  const authorization = await bearerOf(page)
  const task = await taskDueToday(request, authorization, `🛒 Indkøb ${crypto.randomUUID().slice(0, 8)}`)
  await submit(request, authorization, { type: 'set_priority', task, priority: { seen: 'normal', to: 'high' } })
  await page.goto('/#/settings')
  await page.getByRole('radio', { name: 'Leave them as they are' }).click()
  await page.goto(`/#/task/${task}`)
  await page.reload()
  await expect(page.getByRole('textbox', { name: 'Title' })).toBeVisible()
  await expect(page.locator('.over-text')).toHaveCount(0)
})
