import type { NewDevice } from '../api/schema'

export type PushSupport = 'ready' | 'needs_home_screen' | 'not_possible'

export interface Subscription {
  readonly key: string | undefined
  readonly device: NewDevice
  end(): Promise<void>
}

export interface PushBrowser {
  readonly support: PushSupport
  permission(): NotificationPermission
  askPermission(): Promise<NotificationPermission>
  subscription(): Promise<Subscription | undefined>
  subscribe(key: string): Promise<Subscription>
  closeNotifications(): Promise<void>
}

function supportOf(worker: Promise<unknown> | undefined): PushSupport {
  if (worker === undefined) return 'not_possible'
  if ('PushManager' in window && 'Notification' in window) return 'ready'
  return 'standalone' in navigator && navigator.standalone === false ? 'needs_home_screen' : 'not_possible'
}

function base64url(bytes: ArrayBuffer): string {
  const text = btoa(String.fromCharCode(...new Uint8Array(bytes)))
  return text.replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '')
}

function described(subscription: PushSubscription): Subscription {
  const { applicationServerKey } = subscription.options
  const { p256dh, auth } = subscription.toJSON().keys ?? {}
  if (p256dh === undefined || auth === undefined) throw new Error('the browser gave no keys to encrypt with')
  return {
    key: applicationServerKey === null ? undefined : base64url(applicationServerKey),
    device: { endpoint: subscription.endpoint, keys: { p256dh, auth } },
    end: async () => {
      await subscription.unsubscribe()
    },
  }
}

export function pushBrowser(worker: Promise<unknown> | undefined): PushBrowser {
  const ready = async () => {
    await worker
    return navigator.serviceWorker.ready
  }
  return {
    support: supportOf(worker),
    permission: () => Notification.permission,
    askPermission: () => Notification.requestPermission(),
    async subscription() {
      const found = await (await ready()).pushManager.getSubscription()
      return found === null ? undefined : described(found)
    },
    async subscribe(key) {
      const { pushManager } = await ready()
      return described(await pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key }))
    },
    async closeNotifications() {
      const shown = await (await ready()).getNotifications()
      for (const notification of shown) notification.close()
    },
  }
}
