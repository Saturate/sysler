import { expect, it, vi } from 'vitest'
import { noticeOf, openTask, taskIn } from './notice'

const task = crypto.randomUUID()

function pretendWindows(focus?: () => Promise<unknown>) {
  const page = { focus: focus ?? (() => Promise.resolve()), postMessage: vi.fn() }
  return {
    page,
    matchAll: () => Promise.resolve(focus === undefined ? [] : [page]),
    openWindow: vi.fn(() => Promise.resolve()),
  }
}

it('a reminder names its task, and a later one about the same task takes its place and is heard again', () => {
  const { title, options } = noticeOf({ title: 'Late: Bins', body: 'Due Tue 5 Jan\nHome', task })
  expect(title).toBe('Late: Bins')
  expect(options).toMatchObject({ body: 'Due Tue 5 Jan\nHome', tag: task, renotify: true, data: { task } })
})

it('a message it cannot read still shows something, as browsers demand', () => {
  for (const message of [undefined, null, 'text', 7, [], { title: 7, task: 8 }]) {
    const { title, options } = noticeOf(message)
    expect(title).toBe('Sysler has a reminder for you')
    expect(options).not.toHaveProperty('tag')
  }
})

it('only the ID of a task is ever put into an address', () => {
  for (const wrong of ['../settings', `${task}/x`, '', 'javascript:alert(1)']) expect(taskIn({ task: wrong })).toBeUndefined()
  expect(taskIn({ task })).toBe(task)
})

it('a click opens the task in the window that is already there', async () => {
  const windows = pretendWindows(() => Promise.resolve())
  await openTask({ task }, windows)
  expect(windows.page.postMessage).toHaveBeenCalledWith({ task })
  expect(windows.openWindow).not.toHaveBeenCalled()
})

it('a click opens a new window when there is none, or it cannot be brought forward', async () => {
  for (const windows of [pretendWindows(), pretendWindows(() => Promise.reject(new Error('not allowed')))]) {
    await openTask({ task }, windows)
    expect(windows.openWindow).toHaveBeenCalledWith(`/#/task/${task}`)
    expect(windows.page.postMessage).not.toHaveBeenCalled()
  }
})
