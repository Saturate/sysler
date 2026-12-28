// @vitest-environment happy-dom
import { beforeEach, expect, it, vi } from 'vitest'
import { connect } from '../api/client'
import { PretendPushBrowser, PretendReminderServer } from './pretendPush'
import { NotPermitted, ReminderChannels } from './reminderChannels'

const HERE = 'https://sysler.example.test'

let server: PretendReminderServer
let browser: PretendPushBrowser
let reminders: ReminderChannels
let isConnected: boolean

beforeEach(() => {
  localStorage.clear()
  server = new PretendReminderServer()
  browser = new PretendPushBrowser()
  isConnected = true
  vi.stubGlobal('fetch', async (request: Request) => {
    if (!isConnected) throw new TypeError('offline')
    return (await server.answer(request)) ?? new Response(null, { status: 500 })
  })
  reminders = new ReminderChannels(connect({ accessToken: () => Promise.resolve('token') }, HERE), browser)
})

async function here() {
  return (await reminders.read()).here
}

it('turning reminders on registers this device, and turning them off forgets it everywhere', async () => {
  expect(await here()).toBe('off')
  await reminders.turnOnHere()
  expect(await here()).toBe('on')
  expect([...server.devices.values()]).toEqual(['https://push.example.test/1'])
  await reminders.turnOffHere()
  expect(await here()).toBe('off')
  expect(server.devices.size).toBe(0)
  expect(browser.current).toBeUndefined()
})

it('a refused permission changes nothing', async () => {
  browser.answer = 'denied'
  await expect(reminders.turnOnHere()).rejects.toBeInstanceOf(NotPermitted)
  expect(await here()).toBe('blocked')
  expect(server.devices.size).toBe(0)
})

it('a device the server refuses is not left half registered', async () => {
  server.isRefusing = true
  await expect(reminders.turnOnHere()).rejects.toThrow('unknown push service')
  expect(browser.current).toBeUndefined()
  expect(await here()).toBe('off')
})

it('an iPhone without the app on its home screen is told so', async () => {
  browser.support = 'needs_home_screen'
  expect(await here()).toBe('needs_home_screen')
})

it('opening the app follows a new server key and a new address without asking', async () => {
  await reminders.turnOnHere()
  server.key = 'key-2'
  await reminders.renewHere()
  expect(browser.current?.key).toBe('key-2')
  expect([...server.devices.values()]).toEqual(['https://push.example.test/2'])
  browser.current = undefined
  await reminders.renewHere()
  expect([...server.devices.values()]).toEqual(['https://push.example.test/3'])
  expect(await here()).toBe('on')
  expect(reminders.hasStoppedHere()).toBe(false)
})

it('opening the app says when this device was dropped, until the person decides', async () => {
  await reminders.turnOnHere()
  server.devices.clear()
  await reminders.renewHere()
  expect(reminders.hasStoppedHere()).toBe(true)
  expect(browser.current).toBeUndefined()
  expect(server.devices.size).toBe(0)
  await reminders.turnOnHere()
  expect(reminders.hasStoppedHere()).toBe(false)
  expect(await here()).toBe('on')

  browser.allowed = 'denied'
  await reminders.renewHere()
  expect(reminders.hasStoppedHere()).toBe(true)
  expect(server.devices.size).toBe(0)
  await reminders.turnOffHere()
  expect(reminders.hasStoppedHere()).toBe(false)
  await reminders.renewHere()
  expect(reminders.hasStoppedHere()).toBe(false)
})

it('opening the app does nothing on a device where reminders were never on', async () => {
  isConnected = false
  await reminders.renewHere()
  expect(browser.current).toBeUndefined()
})

it('other devices can be turned off from here, for a phone that was lost', async () => {
  await reminders.turnOnHere()
  server.devices.set('device-lost', 'https://push.example.test/lost')
  expect((await reminders.read()).others).toBe(1)
  await reminders.turnOffElsewhere()
  const { here, others } = await reminders.read()
  expect({ here, others }).toEqual({ here: 'on', others: 0 })
})

it('signing out ends reminders and clears those on the screen, even without a connection', async () => {
  await reminders.turnOnHere()
  browser.shown = 2
  isConnected = false
  await reminders.forgetHere()
  expect(browser.current).toBeUndefined()
  expect(browser.shown).toBe(0)
  isConnected = true
  await reminders.turnOnHere()
  await reminders.forgetHere()
  expect(server.devices.has('device-2')).toBe(false)
})
