import init, { Planner, rankBetween } from './built/browser'

export type { Day, DeviceCopy, DueNow, Queued, Reply, Sent, Typed, Visible } from './built/browser'
export type { QuickAddReply } from '../api/schema'
export { Planner, rankBetween }

let loading: Promise<unknown> | undefined

export async function loadRules(): Promise<void> {
  loading ??= init().catch((error: unknown) => {
    loading = undefined
    throw error
  })
  await loading
}
