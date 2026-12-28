import { useSyncExternalStore } from 'react'

export type Route =
  | { readonly screen: 'today' }
  | { readonly screen: 'settings' }
  | { readonly screen: 'task'; readonly task: string }

export function addressOf(route: Route): string {
  switch (route.screen) {
    case 'today':
      return '#/'
    case 'settings':
      return '#/settings'
    case 'task':
      return `#/task/${route.task}`
  }
}

export function routeAt(hash: string): Route {
  const [, screen, id] = hash.split('/')
  if (screen === 'settings') return { screen }
  if (screen === 'task' && id !== undefined && id !== '') return { screen, task: id }
  return { screen: 'today' }
}

function subscribe(listener: () => void): () => void {
  addEventListener('hashchange', listener)
  return () => {
    removeEventListener('hashchange', listener)
  }
}

export function useRoute(): Route {
  return routeAt(useSyncExternalStore(subscribe, () => location.hash))
}

export function go(route: Route): void {
  location.hash = addressOf(route)
}
