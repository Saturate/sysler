import { expect, test } from '@playwright/test'
import { openSettings, signIn } from './people'

test('a theme follows the person to another device, and stays behind when they sign out', async ({ browser, browserName }) => {
  test.skip(browserName === 'webkit', 'both browsers would change the theme of the same person')
  const [phone, laptop] = [await browser.newContext(), await browser.newContext()]
  const [onPhone, onLaptop] = [await phone.newPage(), await laptop.newPage()]
  const theme = (page: typeof onPhone) => expect(page.locator('.app'))
  await signIn(onPhone, 'partner')
  await openSettings(onPhone)
  const saved = onPhone.waitForResponse((reply) => reply.request().method() === 'PATCH' && reply.url().endsWith('/v1/me'))
  await onPhone.getByRole('radio', { name: 'Clementine' }).click()
  expect((await saved).status()).toBe(200)

  await onLaptop.goto('/')
  await theme(onLaptop).toHaveAttribute('data-theme', 'freesia')
  await signIn(onLaptop, 'partner')
  await theme(onLaptop).toHaveAttribute('data-theme', 'clementine')

  await openSettings(onLaptop)
  await onLaptop.getByRole('button', { name: 'Sign out' }).click()
  await expect(onLaptop.getByRole('button', { name: 'Sign in' })).toBeVisible()
  await theme(onLaptop).toHaveAttribute('data-theme', 'freesia')
  await phone.close()
  await laptop.close()
})
