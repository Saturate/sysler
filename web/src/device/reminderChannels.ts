import { t } from '@lingui/core/macro'
import { type Api, dataOf, RequestRefused } from '../api/client'
import type { ReminderChannelsView } from '../api/schema'
import type { PushBrowser, PushSupport } from './pushBrowser'

export type Here = 'on' | 'off' | 'blocked' | Exclude<PushSupport, 'ready'>

export interface ReminderChoice extends ReminderChannelsView {
  readonly here: Here
  readonly others: number
}

const SAVED = 'sysler-reminder-device'

export class NotPermitted extends Error {
  override readonly name = 'NotPermitted'
}

export class ReminderChannels {
  readonly #api: Api
  readonly #browser: PushBrowser
  readonly #listeners = new Set<() => void>()
  #hasStopped = false

  constructor(api: Api, browser: PushBrowser) {
    this.#api = api
    this.#browser = browser
  }

  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }

  readonly hasStoppedHere = (): boolean => this.#hasStopped

  async read(): Promise<ReminderChoice> {
    const channels = await dataOf(this.#api.GET('/v1/me/reminders'))
    const id = localStorage.getItem(SAVED)
    const devices = channels.app?.devices ?? []
    const here = await this.#here(id !== null && devices.includes(id))
    return { ...channels, here, others: devices.filter((device) => device !== id).length }
  }

  async useNtfy(ntfy: boolean): Promise<void> {
    await dataOf(this.#api.PATCH('/v1/me/reminders', { body: { ntfy } }))
  }

  async turnOnHere(): Promise<void> {
    if ((await this.#browser.askPermission()) !== 'granted') throw new NotPermitted()
    const { app } = await dataOf(this.#api.GET('/v1/me/reminders'))
    if (app == null) return
    const left = await this.#browser.subscription()
    await left?.end()
    await this.#register(app.key)
    this.#say(false)
  }

  async turnOffHere(): Promise<void> {
    const id = localStorage.getItem(SAVED)
    if (id !== null) await this.#remove(id)
    localStorage.removeItem(SAVED)
    this.#say(false)
    await (await this.#browser.subscription())?.end()
  }

  async turnOffElsewhere(): Promise<void> {
    const { app } = await dataOf(this.#api.GET('/v1/me/reminders'))
    const here = localStorage.getItem(SAVED)
    for (const device of app?.devices ?? []) if (device !== here) await this.#remove(device)
  }

  async renewHere(): Promise<void> {
    const id = localStorage.getItem(SAVED)
    if (id === null || this.#browser.support !== 'ready') return
    const { app } = await dataOf(this.#api.GET('/v1/me/reminders'))
    if (app == null) return
    const isKnown = app.devices.includes(id)
    if (isKnown && this.#browser.permission() === 'granted') {
      await this.#register(app.key)
      return
    }
    this.#say(true)
    await (await this.#browser.subscription())?.end()
    if (isKnown) await this.#remove(id)
  }

  async forgetHere(): Promise<void> {
    if (this.#browser.support !== 'ready') return
    const id = localStorage.getItem(SAVED)
    this.#say(false)
    await Promise.allSettled([
      this.#browser.closeNotifications(),
      this.#browser.subscription().then((subscription) => subscription?.end()),
      id === null ? undefined : this.#remove(id),
    ])
  }

  async #here(isKnown: boolean): Promise<Here> {
    const { support } = this.#browser
    if (support !== 'ready') return support
    if (this.#browser.permission() === 'denied') return 'blocked'
    return isKnown && (await this.#browser.subscription()) !== undefined ? 'on' : 'off'
  }

  async #register(key: string): Promise<void> {
    const before = localStorage.getItem(SAVED)
    let subscription = await this.#browser.subscription()
    if (subscription !== undefined && subscription.key !== key) {
      await subscription.end()
      subscription = undefined
    }
    subscription ??= await this.#browser.subscribe(key)
    const { id } = await dataOf(this.#api.PUT('/v1/me/devices', { body: subscription.device })).catch(
      async (error: unknown) => {
        if (before === null) await subscription.end()
        throw error
      },
    )
    localStorage.setItem(SAVED, id)
    if (before !== null && before !== id) await this.#remove(before)
  }

  async #remove(device: string): Promise<void> {
    const { error, response } = await this.#api.DELETE('/v1/me/devices/{device}', { params: { path: { device } } })
    if (response.ok || response.status === 404) return
    throw new RequestRefused(error?.error, error?.message ?? t`the server did not answer`)
  }

  #say(hasStopped: boolean): void {
    this.#hasStopped = hasStopped
    for (const listener of this.#listeners) listener()
  }
}
