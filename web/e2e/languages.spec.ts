import { expect, test } from '@playwright/test'
import { signIn } from './people'

test.use({ locale: 'da-DK', serviceWorkers: 'block' })

test('a Danish phone gets Sysler in Danish, on every screen', async ({ page }) => {
  let language: 'da' | 'en' | null = null
  await page.route('**/v1/me', async (route) => {
    const sent: unknown = route.request().method() === 'PATCH' ? route.request().postDataJSON() : undefined
    if (typeof sent === 'object' && sent !== null && 'language' in sent) language = sent.language === 'en' ? 'en' : 'da'
    const reply = await route.fetch({ method: 'GET', postData: '' })
    const me: unknown = await reply.json()
    await route.fulfill({ response: reply, json: Object.assign({}, me, { language }) })
  })
  await signIn(page, 'allan')
  await expect.poll(() => language).toBe('da')
  await expect(page.locator('html')).toHaveAttribute('lang', 'da')
  await expect(page.getByRole('region', { name: 'I dag' })).toBeVisible()
  for (const [address, heading] of [
    ['week', 'Denne uge'],
    ['search', 'Søg'],
    ['trash', 'Papirkurv'],
    ['new-project', 'Nyt projekt'],
    ['settings', 'Indstillinger'],
  ] as const) {
    await page.goto(`/#/${address}`)
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible()
  }
  await page.getByRole('radio', { name: 'English' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible()
  await expect.poll(() => language).toBe('en')
  await page.unrouteAll({ behavior: 'ignoreErrors' })
})
