import { useSyncExternalStore } from 'react'

export const THEMES = ['freesia', 'clementine'] as const
export const MODES = ['device', 'light', 'dark'] as const
export type Theme = (typeof THEMES)[number]
export type Mode = (typeof MODES)[number]

export interface Look {
  readonly theme: Theme
  readonly mode: Mode
}

const KEY = 'sysler-look'
const DEFAULT: Look = { theme: 'freesia', mode: 'device' }
const listeners = new Set<() => void>()

function savedLook(): Look {
  const [theme, mode] = (localStorage.getItem(KEY) ?? '').split(' ')
  return {
    theme: THEMES.find((known) => known === theme) ?? DEFAULT.theme,
    mode: MODES.find((known) => known === mode) ?? DEFAULT.mode,
  }
}

let look: Look | undefined

function current(): Look {
  look ??= savedLook()
  return look
}

export function choose(changes: Partial<Look>): void {
  look = { ...current(), ...changes }
  localStorage.setItem(KEY, `${look.theme} ${look.mode}`)
  for (const listener of listeners) listener()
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

export function useLook(): Look & { readonly shown: 'light' | 'dark' } {
  const chosen = useSyncExternalStore(subscribe, current)
  const isDeviceDark = useSyncExternalStore(subscribeToDevice, () => darkDevice().matches)
  const deviceMode = isDeviceDark ? 'dark' : 'light'
  return { ...chosen, shown: chosen.mode === 'device' ? deviceMode : chosen.mode }
}
