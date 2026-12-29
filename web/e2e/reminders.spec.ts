import { type BrowserContext, expect, type Page, test, type Worker } from '@playwright/test'
import { openSettings, signIn } from './people'

async function pretendPushService(context: BrowserContext): Promise<void> {
  await context.addInitScript(() => {
    if (!('PushManager' in window)) return
    const SAVED = 'pretend-subscription'
    const base64url = (bytes: ArrayBuffer) =>
      btoa(String.fromCharCode(...new Uint8Array(bytes)))
        .replaceAll('+', '-')
        .replaceAll('/', '_')
        .replaceAll('=', '')
    const bytesOf = (text: string) => {
      const plain = atob(text.replaceAll('-', '+').replaceAll('_', '/'))
      return Uint8Array.from(plain, (character) => character.charCodeAt(0)).buffer
    }
    const opened = (saved: string) => {
      const [endpoint = '', p256dh = '', auth = '', applicationServerKey = ''] = saved.split(' ')
      return {
        endpoint,
        options: { applicationServerKey: bytesOf(applicationServerKey) },
        toJSON: () => ({ endpoint, keys: { p256dh, auth } }),
        unsubscribe: () => {
          localStorage.removeItem(SAVED)
          return Promise.resolve(true)
        },
      }
    }
    Object.assign(PushManager.prototype, {
      getSubscription: () => {
        const saved = localStorage.getItem(SAVED)
        return Promise.resolve(saved === null ? null : opened(saved))
      },
      subscribe: async ({ applicationServerKey }: { applicationServerKey: string }) => {
        const pair = await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, true, ['deriveBits'])
        const p256dh = base64url(await crypto.subtle.exportKey('raw', pair.publicKey))
        const auth = base64url(crypto.getRandomValues(new Uint8Array(16)).buffer)
        const endpoint = `https://fcm.googleapis.com/fcm/send/${crypto.randomUUID()}`
        const saved = [endpoint, p256dh, auth, applicationServerKey].join(' ')
        localStorage.setItem(SAVED, saved)
        return opened(saved)
      },
    })
  })
}

function thisDevice(page: Page) {
  return page.getByRole('checkbox', { name: 'On this device' })
}

async function noteAcceptedReminders(worker: Worker): Promise<() => Promise<unknown>> {
  await worker.evaluate(() => {
    const accepted: unknown[] = []
    Object.assign(globalThis, { accepted })
    const show = Reflect.get(ServiceWorkerRegistration.prototype, 'showNotification')
    ServiceWorkerRegistration.prototype.showNotification = async function (title, options) {
      await show.call(this, title, options)
      accepted.push({ title, body: options?.body, tag: options?.tag })
    }
  })
  return () => worker.evaluate((): unknown => Reflect.get(globalThis, 'accepted'))
}

test.describe('in a browser that can show reminders', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'only Chromium lets a test allow notifications')

  test('a person turns on reminders here, and signing out turns them off', async ({ context, page }) => {
    await pretendPushService(context)
    await context.grantPermissions(['notifications'])
    await signIn(page, 'allan')
    await openSettings(page)
    await expect(thisDevice(page)).not.toBeChecked()
    const added = page.waitForResponse((reply) => reply.request().method() === 'PUT')
    await thisDevice(page).click()
    expect((await added).status()).toBe(200)
    await expect(thisDevice(page)).toBeChecked()
    await page.reload()
    await expect(thisDevice(page)).toBeChecked()

    const removed = page.waitForResponse((reply) => reply.request().method() === 'DELETE')
    await page.getByRole('button', { name: 'Sign out' }).click()
    expect((await removed).status()).toBe(204)
    await expect(page.getByRole('button', { name: 'Sign in' })).toBeVisible()
  })

  test('a reminder is shown while no page of the app is open, whatever other browsers on this machine do', async ({ context, page }) => {
    await context.grantPermissions(['notifications'])
    await page.goto('/')
    await page.evaluate(async () => {
      await navigator.serviceWorker.ready
    })
    const [worker] = context.serviceWorkers()
    if (worker === undefined) throw new Error('the app has no worker')
    const acceptedReminders = await noteAcceptedReminders(worker)
    const elsewhere = await context.newPage()
    const browser = await context.newCDPSession(elsewhere)
    const registered = new Promise<string>((resolve) => {
      browser.on('ServiceWorker.workerRegistrationUpdated', ({ registrations }) => {
        const ours = registrations.find(({ scopeURL, isDeleted }) => scopeURL === 'http://localhost:5173/' && !isDeleted)
        if (ours !== undefined) resolve(ours.registrationId)
      })
    })
    await browser.send('ServiceWorker.enable')
    const registrationId = await registered
    await page.close()

    const task = crypto.randomUUID()
    const data = JSON.stringify({ title: 'Bins', body: 'Due Tue 5 Jan at 08:00\nHome', task })
    await browser.send('ServiceWorker.deliverPushMessage', { origin: 'http://localhost:5173', registrationId, data })
    await expect
      .poll(acceptedReminders)
      .toEqual([{ title: 'Bins', body: 'Due Tue 5 Jan at 08:00\nHome', tag: task }])
  })

  test('the browser finds nothing that stops it from installing the app', async ({ context, page }) => {
    await page.goto('/')
    const browser = await context.newCDPSession(page)
    const { errors, data } = await browser.send('Page.getAppManifest')
    expect(errors).toEqual([])
    expect(data).toContain('"Sysler"')
    const { installabilityErrors } = await browser.send('Page.getInstallabilityErrors')
    expect(installabilityErrors.map(({ errorId }) => errorId).filter((id) => id !== 'in-incognito')).toEqual([])
  })
})

test('ntfy can be turned off, and the app says when nothing reaches the person', async ({ page }) => {
  await signIn(page, 'partner')
  await openSettings(page)
  const ntfy = page.getByRole('checkbox', { name: 'In the ntfy app' })
  await expect(ntfy).toBeChecked()
  await expect(page.getByText(/^sysler-[0-9a-f]{32}$/)).toBeVisible()
  await ntfy.click()
  await expect(page.getByText('No reminders reach you now')).toBeVisible()
  await ntfy.click()
  await expect(page.getByText('No reminders reach you now')).toHaveCount(0)
})

test('Safari on an iPhone is told to put the app on the home screen', async ({ browserName, page }) => {
  test.skip(browserName !== 'webkit', 'only for Safari')
  await page.addInitScript(() => {
    Reflect.deleteProperty(window, 'PushManager')
    Object.defineProperty(navigator, 'standalone', { value: false })
  })
  await signIn(page, 'allan')
  await openSettings(page)
  await expect(page.getByText('tap Share and then Add to Home Screen')).toBeVisible()
  await expect(thisDevice(page)).toBeDisabled()
})
