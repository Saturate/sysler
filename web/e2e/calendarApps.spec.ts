import { expect, test } from '@playwright/test'
import { bearerOf, everythingKeptBy, signIn, submit, taskDueToday } from './people'

const NAMES_OF_CALENDARS = '<propfind xmlns="DAV:"><prop><displayname/></prop></propfind>'

test('a calendar app opens with a password that is shown once and stops when it is removed', async ({
  page,
  request,
}) => {
  await signIn(page, 'allan')
  const projectName = `Trip ${crypto.randomUUID().slice(0, 4)}`
  const bearer = await bearerOf(page)
  await taskDueToday(request, bearer, 'Water the plants')
  await submit(request, bearer, { type: 'create_project', project: crypto.randomUUID(), name: projectName })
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

  const project = apps.getByRole('checkbox', { name: projectName })
  await expect(project).toBeChecked()
  expect(await (await open()).text()).toContain(projectName)
  await project.click()
  await expect(project).not.toBeChecked()
  expect(await (await open()).text()).not.toContain(projectName)
  await page.reload()
  await expect(project).not.toBeChecked()

  await apps.getByRole('button', { name: `Remove the app ${name}` }).click()
  await apps.getByRole('button', { name: 'Yes, remove' }).click()
  await expect(app).toHaveCount(0)
  expect((await open()).status()).toBe(401)
})

test('a person chooses whether calendar apps show unfinished tasks on today', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'every browser signs in as the same person, who has one such choice')
  await signIn(page, 'allan')
  await page.goto('/#/settings')
  const name = `Phone ${crypto.randomUUID().slice(0, 4)}`
  const apps = page.getByRole('region', { name: 'Calendar apps' })
  await apps.getByLabel('Which app').fill(name)
  await apps.getByRole('button', { name: 'Make a password' }).click()
  await apps.getByRole('button', { name: 'I have added it' }).click()

  const overdue = apps.getByRole('checkbox', { name: 'Show unfinished tasks on today' })
  await expect(overdue).toBeChecked()
  await overdue.click()
  await expect(overdue).not.toBeChecked()
  await page.reload()
  await expect(overdue).not.toBeChecked()
  await overdue.click()
  await expect(overdue).toBeChecked()
})
