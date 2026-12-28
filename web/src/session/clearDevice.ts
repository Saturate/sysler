import { deleteDB } from 'idb'

export async function clearDevice(): Promise<void> {
  const databases = await indexedDB.databases()
  await Promise.all(databases.flatMap(({ name }) => (name === undefined ? [] : [deleteDB(name)])))
  localStorage.clear()
  sessionStorage.clear()
}
