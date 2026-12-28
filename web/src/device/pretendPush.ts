import type { ReminderChannelsView } from '../api/schema'
import type { PushBrowser, PushSupport, Subscription } from './pushBrowser'

export class PretendPushBrowser implements PushBrowser {
  support: PushSupport = 'ready'
  allowed: NotificationPermission = 'default'
  answer: NotificationPermission = 'granted'
  current: Subscription | undefined
  shown = 0
  #made = 0

  permission(): NotificationPermission {
    return this.allowed
  }

  askPermission(): Promise<NotificationPermission> {
    if (this.allowed === 'default') this.allowed = this.answer
    return Promise.resolve(this.allowed)
  }

  subscription(): Promise<Subscription | undefined> {
    return Promise.resolve(this.current)
  }

  subscribe(key: string): Promise<Subscription> {
    if (this.current !== undefined) return Promise.reject(new DOMException('another key', 'InvalidStateError'))
    this.#made += 1
    this.current = {
      key,
      device: { endpoint: `https://push.example.test/${this.#made}`, keys: { p256dh: 'p', auth: 'a' } },
      end: () => {
        this.current = undefined
        return Promise.resolve()
      },
    }
    return Promise.resolve(this.current)
  }

  closeNotifications(): Promise<void> {
    this.shown = 0
    return Promise.resolve()
  }
}

export class PretendReminderServer {
  key = 'key-1'
  hasApp = true
  hasNtfy = true
  ntfyIsOn = true
  isRefusing = false
  readonly devices = new Map<string, string>()

  async answer(request: Request): Promise<Response | undefined> {
    const { pathname } = new URL(request.url)
    const device = /^\/v1\/me\/devices\/(.+)$/.exec(pathname)?.[1]
    if (device !== undefined) {
      const wasThere = this.devices.delete(device)
      return wasThere ? new Response(null, { status: 204 }) : Response.json({ error: 'not_found', message: 'not found' }, { status: 404 })
    }
    if (pathname === '/v1/me/devices') return this.#add(await request.json())
    if (pathname !== '/v1/me/reminders') return undefined
    if (request.method === 'PATCH') this.ntfyIsOn = !this.ntfyIsOn
    return Response.json(this.#view())
  }

  #add(body: unknown): Response {
    if (typeof body !== 'object' || body === null || !('endpoint' in body)) throw new Error('no address was sent')
    const endpoint = String(body.endpoint)
    if (this.isRefusing) return Response.json({ error: 'invalid_request', message: 'unknown push service' }, { status: 400 })
    const id = `device-${endpoint.split('/').at(-1) ?? ''}`
    this.devices.set(id, endpoint)
    return Response.json({ id })
  }

  #view(): ReminderChannelsView {
    return {
      ntfy: this.hasNtfy ? { server: 'https://ntfy.example.test/', topic: 'sysler-topic', on: this.ntfyIsOn } : null,
      app: this.hasApp ? { key: this.key, devices: [...this.devices.keys()] } : null,
    }
  }
}
