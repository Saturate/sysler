const TASK_ID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/

interface PageWindow {
  focus(): Promise<unknown>
  postMessage(message: { readonly task: string }): void
}

interface Windows {
  matchAll(options: { type: 'window'; includeUncontrolled: true }): Promise<readonly PageWindow[]>
  openWindow(address: string): Promise<unknown>
}

function textIn(message: unknown, name: string): string | undefined {
  if (typeof message !== 'object' || message === null) return undefined
  const value: unknown = Object.entries(message).find(([key]) => key === name)?.[1]
  return typeof value === 'string' ? value : undefined
}

export function taskIn(message: unknown): string | undefined {
  const task = textIn(message, 'task')
  return task !== undefined && TASK_ID.test(task) ? task : undefined
}

export function noticeOf(message: unknown) {
  const task = taskIn(message)
  return {
    title: textIn(message, 'title') ?? 'Sysler has a reminder for you',
    options: {
      body: textIn(message, 'body') ?? 'Open Sysler to see it.',
      icon: '/icon-192.png',
      badge: '/badge-96.png',
      data: { task },
      ...(task === undefined ? {} : { tag: task, renotify: true }),
    },
  }
}

export async function openTask(notice: unknown, windows: Windows): Promise<void> {
  const task = taskIn(notice)
  const [open] = await windows.matchAll({ type: 'window', includeUncontrolled: true })
  const isShown = await open?.focus().then(
    () => true,
    () => false,
  )
  if (open === undefined || isShown !== true) await windows.openWindow(task === undefined ? '/' : `/#/task/${task}`)
  else if (task !== undefined) open.postMessage({ task })
}
