import { flushSync } from 'react-dom'
import { isCalm } from '../parts/calm'
import { routeAt } from './route'

const TITLE = 'opened-task'

function rowOfTaskAt(hash: string): HTMLElement | null {
  const route = routeAt(hash)
  if (route.screen !== 'task') return null
  return document.querySelector(`[data-slides="${CSS.escape(route.task)}"] .name`)
}

function name(element: HTMLElement | null, isNamed: boolean): void {
  if (element !== null) element.style.viewTransitionName = isNamed ? TITLE : ''
}

export function changeScreen(show: () => void, from: string, to: string): void {
  if (!('startViewTransition' in document) || isCalm()) {
    show()
    return
  }
  const opened = rowOfTaskAt(to)
  let closed: HTMLElement | null = null
  name(opened, true)
  const change = document.startViewTransition(() => {
    flushSync(show)
    name(opened, false)
    closed = rowOfTaskAt(from)
    name(closed, true)
  })
  const finish = () => {
    name(closed, false)
  }
  change.ready.catch(() => undefined)
  change.finished.then(finish, finish)
}
