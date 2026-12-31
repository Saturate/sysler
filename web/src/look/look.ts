import { useSyncExternalStore } from 'react'
import type { Theme } from '../api/schema'
import type { PersonalChoice } from '../device/exchange'
import { THEMES, themeNamed } from './themes'

export const MODES = ['device', 'light', 'dark'] as const
export type Mode = (typeof MODES)[number]

export const PICTURES = ['icons', 'emojis'] as const
export type Pictures = (typeof PICTURES)[number]

interface Look {
  readonly picked: Theme | undefined
  readonly mode: Mode
  readonly pictures: Pictures
}

const KEY = 'sysler-look'
const UNSENT = 'sysler-theme-unsent'
const NONE_PICKED = 'default'
const DEFAULT_THEME = themeNamed(__THEME__) ?? THEMES[0]
const listeners = new Set<() => void>()

function savedLook(): Look {
  const [theme, mode, pictures] = (localStorage.getItem(KEY) ?? '').split(' ')
  return {
    picked: themeNamed(theme),
    mode: MODES.find((known) => known === mode) ?? 'device',
    pictures: PICTURES.find((known) => known === pictures) ?? 'icons',
  }
}

let look: Look | undefined

function current(): Look {
  look ??= savedLook()
  return look
}

function tellListeners(): void {
  for (const listener of listeners) listener()
}

function change(next: Look): void {
  const { picked, mode, pictures } = current()
  if (next.picked === picked && next.mode === mode && next.pictures === pictures) return
  look = next
  localStorage.setItem(KEY, `${next.picked ?? NONE_PICKED} ${next.mode} ${next.pictures}`)
  tellListeners()
}

export function chooseMode(mode: Mode): void {
  change({ ...current(), mode })
}

export function choosePictures(pictures: Pictures): void {
  change({ ...current(), pictures })
}

export function pickTheme(theme: Theme): void {
  localStorage.setItem(UNSENT, theme)
  change({ ...current(), picked: theme })
}

export function forgetLook(): void {
  localStorage.removeItem(KEY)
  localStorage.removeItem(UNSENT)
  look = undefined
  tellListeners()
}

export const personalTheme: PersonalChoice<Theme> = {
  unsent: () => themeNamed(localStorage.getItem(UNSENT)),
  usual: () => undefined,
  settle(sent) {
    if (localStorage.getItem(UNSENT) === sent) localStorage.removeItem(UNSENT)
  },
  follow(theme) {
    if (localStorage.getItem(UNSENT) === null) change({ ...current(), picked: theme ?? undefined })
  },
  forget() {
    localStorage.removeItem(UNSENT)
  },
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

const darkDevice = () => matchMedia('(prefers-color-scheme: dark)')

function subscribeToDevice(listener: () => void): () => void {
  const device = darkDevice()
  device.addEventListener('change', listener)
  return () => {
    device.removeEventListener('change', listener)
  }
}

export function usePictures(): Pictures {
  return useSyncExternalStore(subscribe, () => current().pictures)
}

interface ShownLook {
  readonly theme: Theme
  readonly mode: Mode
  readonly shown: 'light' | 'dark'
  readonly pictures: Pictures
}

export function useLook(): ShownLook {
  const { picked, mode, pictures } = useSyncExternalStore(subscribe, current)
  const isDeviceDark = useSyncExternalStore(subscribeToDevice, () => darkDevice().matches)
  const deviceMode = isDeviceDark ? 'dark' : 'light'
  return { theme: picked ?? DEFAULT_THEME, mode, pictures, shown: mode === 'device' ? deviceMode : mode }
}
