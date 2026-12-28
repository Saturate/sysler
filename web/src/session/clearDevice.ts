import { deleteDB } from 'idb'

export async function clearDevice(): Promise<void> {
  const databases = await indexedDB.databases()
  await Promise.all(databases.flatMap(({ name }) => (name === undefined ? [] : [deleteDB(name)])))
  if ('caches' in globalThis) {
    const names = await caches.keys()
    await Promise.all(names.map((name) => caches.delete(name)))
  }
  localStorage.clear()
  sessionStorage.clear()
}
