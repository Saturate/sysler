import { type AppFiles, answerFrom, keepFiles, removeOldFiles } from './files'
import { noticeOf, openTask } from './notice'

declare const self: ServiceWorkerGlobalScope
declare const __APP_FILES__: AppFiles

self.addEventListener('install', (event) => {
  event.waitUntil(keepFiles(__APP_FILES__, caches).then(() => self.skipWaiting()))
})

self.addEventListener('activate', (event) => {
  event.waitUntil(removeOldFiles(__APP_FILES__, caches).then(() => self.clients.claim()))
})

self.addEventListener('fetch', (event) => {
  const answer = answerFrom(__APP_FILES__, caches, event.request, self.location.origin, () =>
    fetch(event.request),
  )
  if (answer !== undefined) event.respondWith(answer)
})

function messageIn(data: PushMessageData | null): unknown {
  try {
    return data?.json()
  } catch {
    return undefined
  }
}

self.addEventListener('push', (event) => {
  const { title, options } = noticeOf(messageIn(event.data))
  event.waitUntil(self.registration.showNotification(title, options))
})

self.addEventListener('notificationclick', (event) => {
  event.notification.close()
  event.waitUntil(openTask(event.notification.data, self.clients))
})
