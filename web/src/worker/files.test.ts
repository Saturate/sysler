import { beforeEach, expect, it, vi } from 'vitest'
import { type AppFiles, answerFrom, keepFiles, removeOldFiles } from './files'

const HERE = 'https://sysler.example.test'
const old: AppFiles = { version: 'old', paths: ['/assets/app-1.js'] }
const next: AppFiles = { version: 'new', paths: ['/assets/app-2.js'] }

function pretendCaches() {
  const kept = new Map<string, Map<string, string>>()
  const open = (name: string) => {
    const files = kept.get(name) ?? new Map<string, string>()
    kept.set(name, files)
    return Promise.resolve({
      addAll: (requests: readonly Request[]) => {
        for (const { url } of requests) files.set(new URL(url).pathname, `${name}:${new URL(url).pathname}`)
        return Promise.resolve()
      },
      match: (path: string) => {
        const body = files.get(path)
        return Promise.resolve(body === undefined ? undefined : new Response(body))
      },
    })
  }
  return {
    kept,
    open: vi.fn(open),
    keys: () => Promise.resolve([...kept.keys()]),
    delete: (name: string) => Promise.resolve(kept.delete(name)),
  }
}

let caches: ReturnType<typeof pretendCaches>

function asked(path: string, options: { mode?: 'navigate' | 'cors'; method?: string } = {}) {
  const url = new URL(path, HERE).href
  const request = { url, method: options.method ?? 'GET', mode: options.mode ?? 'cors' }
  return answerFrom(old, caches, request, HERE, () => Promise.resolve(new Response(`network:${url}`)))
}

beforeEach(() => {
  vi.stubGlobal('location', new URL(HERE))
  caches = pretendCaches()
})

it('opens the page and its files without the network, also when coming back from signing in', async () => {
  await keepFiles(old, caches)
  expect(await (await asked('/', { mode: 'navigate' }))?.text()).toBe('sysler-app-old:/')
  expect(await (await asked('/callback?code=x', { mode: 'navigate' }))?.text()).toBe('sysler-app-old:/')
  expect(await (await asked('/assets/app-1.js'))?.text()).toBe('sysler-app-old:/assets/app-1.js')
})

it('never answers for the API or for anyone else, so nobody sees old or private replies from it', () => {
  expect(asked('/v1/today')).toBeUndefined()
  expect(asked('/openapi.json', { mode: 'navigate' })).toBeUndefined()
  expect(asked('https://id.example.test/')).toBeUndefined()
  expect(asked('/', { method: 'POST' })).toBeUndefined()
})

it('uses the network when a kept file has been cleared', async () => {
  expect(await (await asked('/assets/app-1.js'))?.text()).toBe(`network:${HERE}/assets/app-1.js`)
})

it('removes the files of older versions and nothing else', async () => {
  await keepFiles(old, caches)
  await keepFiles(next, caches)
  await caches.open('someone-elses')
  await removeOldFiles(next, caches)
  expect([...caches.kept.keys()]).toEqual(['sysler-app-new', 'someone-elses'])
})
