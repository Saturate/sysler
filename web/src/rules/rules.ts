import init, { Planner } from './built/browser'

export type { DeviceCopy, DueNow, Queued, Reply, Typed, Visible } from './built/browser'
export { Planner }

let loading: Promise<unknown> | undefined

export async function loadRules(): Promise<void> {
  loading ??= init().catch((error: unknown) => {
    loading = undefined
    throw error
  })
  await loading
}
