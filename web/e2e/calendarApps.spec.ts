import { expect, test } from '@playwright/test'
import { bearerOf, everythingKeptBy, signIn, taskDueToday } from './people'

const NAMES_OF_CALENDARS = '<propfind xmlns="DAV:"><prop><displayname/></prop></propfind>'

test('a calendar app opens with a password that is shown once and stops when it is removed', async ({
  page,
  request,
}) => {
  await signIn(page, 'allan')
  await taskDueToday(request, await bearerOf(page), 'Water the plants')
  await page.goto('/#/settings')
  const name = `Fastmail ${crypto.randomUUID().slice(0, 4)}`
  const apps = page.getByRole('region', { name: 'Calendar apps' })
  await apps.getByLabel('Which app').fill(name)
  await apps.getByRole('button', { name: 'Make a password' }).click()

  const connect = apps.getByRole('group', { name: `Connect ${name}` })
  await expect(connect.locator('code')).toHaveCount(3)
  const [address = '', username = '', password = ''] = await connect.locator('code').allTextContents()
  expect(password).toMatch(/^(\w{5}-){4}\w{5}$/)
  const open = () =>
    request.fetch(`${address}calendars/`, {
      method: 'PROPFIND',
      headers: { authorization: `Basic ${btoa(`${username}:${password}`)}`, depth: '1' },
      data: NAMES_OF_CALENDARS,
    })
  const opened = await open()
  expect(opened.status()).toBe(207)
  expect(await opened.text()).toContain('/dav/calendars/')

  await connect.getByRole('button', { name: 'I have added it' }).click()
  await expect(page.getByText(password)).toHaveCount(0)
  expect(await everythingKeptBy(page)).not.toContain(password)
  await page.reload()
  const app = apps.getByRole('listitem').filter({ hasText: name })
  await expect(app).toContainText('Last used')

  await apps.getByRole('button', { name: `Remove the app ${name}` }).click()
  await apps.getByRole('button', { name: 'Yes, remove' }).click()
  await expect(app).toHaveCount(0)
  expect((await open()).status()).toBe(401)
})
