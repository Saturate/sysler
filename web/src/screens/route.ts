import { useSyncExternalStore } from 'react'
import { dateIn } from '../parts/period'
import { changeScreen } from './changeScreen'

export type Route =
  | { readonly screen: 'week' | 'month'; readonly day: string | undefined }
  | { readonly screen: 'today' | 'search' | 'settings' | 'trash' | 'new-project' }
  | { readonly screen: 'board'; readonly project: string | undefined }
  | { readonly screen: 'project'; readonly project: string }
  | { readonly screen: 'task'; readonly task: string }

export function addressOf(route: Route): string {
  switch (route.screen) {
    case 'today':
      return '#/'
    case 'week':
    case 'month':
      return route.day === undefined ? `#/${route.screen}` : `#/${route.screen}/${route.day}`
    case 'search':
    case 'settings':
    case 'trash':
    case 'new-project':
      return `#/${route.screen}`
    case 'board':
      return route.project === undefined ? '#/board' : `#/board/${route.project}`
    case 'project':
      return `#/project/${route.project}`
    case 'task':
      return `#/task/${route.task}`
  }
}

export function pageOf(route: Route): string {
  return addressOf('day' in route ? { ...route, day: undefined } : route)
}

export function routeAt(hash: string): Route {
  const [, screen, id = ''] = hash.split('/')
  switch (screen) {
    case 'week':
    case 'month':
      return { screen, day: dateIn(id) }
    case 'search':
    case 'settings':
    case 'trash':
    case 'new-project':
      return { screen }
    case 'board':
      return { screen, project: id === '' ? undefined : id }
    case 'project':
      return id === '' ? { screen: 'today' } : { screen, project: id }
    case 'task':
      return id === '' ? { screen: 'today' } : { screen, task: id }
    case undefined:
    default:
      return { screen: 'today' }
  }
}

function subscribe(listener: () => void): () => void {
  let isAnimatedByTheBrowser = false
  const onPop = ({ hasUAVisualTransition }: PopStateEvent) => {
    isAnimatedByTheBrowser = hasUAVisualTransition
  }
  const onChange = ({ oldURL, newURL }: HashChangeEvent) => {
    if (isAnimatedByTheBrowser || oldURL === '') listener()
    else changeScreen(listener, new URL(oldURL).hash, new URL(newURL).hash)
    isAnimatedByTheBrowser = false
  }
  addEventListener('popstate', onPop)
  addEventListener('hashchange', onChange)
  return () => {
    removeEventListener('popstate', onPop)
    removeEventListener('hashchange', onChange)
  }
}

export function useRoute(): Route {
  return routeAt(useSyncExternalStore(subscribe, () => location.hash))
}

export function go(route: Route): void {
  location.hash = addressOf(route)
}
