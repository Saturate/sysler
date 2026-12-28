export interface AppFiles {
  readonly version: string
  readonly paths: readonly string[]
}

interface Caches {
  open(name: string): Promise<{
    addAll(requests: Request[]): Promise<void>
    match(path: string): Promise<Response | undefined>
  }>
  keys(): Promise<string[]>
  delete(name: string): Promise<boolean>
}

const PREFIX = 'sysler-app-'
const PAGE = '/'
const PAGES_OF_THE_APP: readonly string[] = [PAGE, '/callback']

export async function keepFiles({ version, paths }: AppFiles, caches: Caches): Promise<void> {
  const cache = await caches.open(PREFIX + version)
  await cache.addAll([PAGE, ...paths].map((path) => new Request(new URL(path, location.origin), { cache: 'reload' })))
}

export async function removeOldFiles({ version }: AppFiles, caches: Caches): Promise<void> {
  const names = await caches.keys()
  const old = names.filter((name) => name.startsWith(PREFIX) && name !== PREFIX + version)
  await Promise.all(old.map((name) => caches.delete(name)))
}

export function answerFrom(
  { version, paths }: AppFiles,
  caches: Caches,
  request: Pick<Request, 'method' | 'mode' | 'url'>,
  origin: string,
  askNetwork: () => Promise<Response>,
): Promise<Response> | undefined {
  const { origin: from, pathname } = new URL(request.url)
  if (request.method !== 'GET' || from !== origin) return undefined
  const isPage = request.mode === 'navigate' && PAGES_OF_THE_APP.includes(pathname)
  if (!isPage && !paths.includes(pathname)) return undefined
  return caches
    .open(PREFIX + version)
    .then((cache) => cache.match(isPage ? PAGE : pathname))
    .then((kept) => kept ?? askNetwork())
}
