import { expect, test } from '@playwright/test'
import { addTasksWhere, bearerOf, signIn, submit, taskDueToday } from './people'

test('two devices change things without a connection and end up the same', async ({ browser, request }) => {
  const [phone, laptop] = [await browser.newContext(), await browser.newContext()]
  const [onPhone, onLaptop] = [await phone.newPage(), await laptop.newPage()]
  await signIn(onPhone, 'allan')
  await signIn(onLaptop, 'allan')
  const authorization = await bearerOf(onPhone)
  const [glass, plants, bins] = ['Glass', 'Plants', 'Bins'].map((name) => `${name} ${crypto.randomUUID()}`)
  if (glass === undefined || plants === undefined || bins === undefined) throw new Error('three titles are needed')
  await taskDueToday(request, authorization, glass)
  await taskDueToday(request, authorization, plants)
  const binned = await taskDueToday(request, authorization, bins)
  for (const page of [onPhone, onLaptop]) {
    await page.reload()
    await expect(page.getByRole('checkbox', { name: bins })).toBeVisible()
  }

  await phone.setOffline(true)
  await laptop.setOffline(true)
  await onPhone.getByRole('checkbox', { name: glass }).click()
  await onPhone.getByRole('checkbox', { name: bins }).click()
  await onLaptop.getByRole('checkbox', { name: plants }).click()
  await expect(onPhone.getByText('2 changes not sent yet')).toBeVisible()
  await expect(onLaptop.getByText('1 change not sent yet')).toBeVisible()
  await expect(onLaptop.getByRole('checkbox', { name: glass })).toBeVisible()
  await submit(request, authorization, { type: 'delete_task', task: binned })

  await phone.setOffline(false)
  await laptop.setOffline(false)
  await expect(onPhone.getByText(/Bins .* was not made: the task is in the trash/)).toBeVisible()
  for (const page of [onPhone, onLaptop]) {
    await expect(page.getByText('not sent yet')).toHaveCount(0)
    await page.reload()
    for (const title of [glass, plants]) await expect(page.getByRole('checkbox', { name: title })).toBeChecked()
    await expect(page.getByRole('checkbox', { name: bins })).toHaveCount(0)
  }
  await phone.close()
  await laptop.close()
})

test('the app opens without a connection, and sends what was changed before it was closed', async ({
  context,
  page,
  request,
}) => {
  await signIn(page, 'allan')
  const title = `Windows ${crypto.randomUUID()}`
  await taskDueToday(request, await bearerOf(page), title)
  await page.reload()
  await expect(page.getByRole('checkbox', { name: title })).toBeVisible()
  await page.evaluate(async () => {
    await navigator.serviceWorker.ready
  })

  await context.setOffline(true)
  await page.getByRole('checkbox', { name: title }).click()
  await expect(page.getByText('1 change not sent yet')).toBeVisible()
  await page.close()

  const reopened = await context.newPage()
  await reopened.goto('/')
  await expect(reopened.getByText('1 change not sent yet')).toBeVisible()
  await expect(reopened.getByRole('checkbox', { name: title })).toBeChecked()

  await context.setOffline(false)
  await expect(reopened.getByText('not sent yet')).toHaveCount(0)
})

test('a task can be written, understood and taken back without a connection', async ({ context, page, request }) => {
  await signIn(page, 'allan')
  const authorization = await bearerOf(page)
  const bins = await taskDueToday(request, authorization, `Bins ${crypto.randomUUID()}`)
  await addTasksWhere(page, request, authorization, bins)
  await page.reload()
  await expect(page.getByLabel('Add a task')).toBeVisible()
  await context.setOffline(true)
  const title = `Glass ${crypto.randomUUID().replaceAll('-', '')}`
  await page.getByLabel('Add a task').fill(`${title} i dag kl. 23:30 !high`)
  await expect(page.getByText('today at 23:30, high priority')).toBeVisible()
  await page.keyboard.press('Enter')
  const added = page.getByRole('checkbox', { name: title })
  await expect(added).toBeVisible()
  await page.getByRole('button', { name: 'Undo' }).click()
  await expect(added).toHaveCount(0)
  await context.setOffline(false)
  await expect(page.getByText('not sent yet')).toHaveCount(0)
  await page.reload()
  await expect(page.getByLabel('Add a task')).toBeVisible()
  await expect(added).toHaveCount(0)
})
