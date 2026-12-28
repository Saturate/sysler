import { type AppFiles, answerFrom, keepFiles, removeOldFiles } from './files'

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
