import { type DBSchema, openDB } from 'idb'

export interface Tokens {
  readonly access: string
  readonly refresh: string
  readonly expiresAt: number
}

export interface TokenStore {
  read(): Promise<Tokens | undefined>
  write(tokens: Tokens): Promise<void>
}

interface SessionDatabase extends DBSchema {
  session: { key: 'tokens'; value: Tokens }
}

async function withDatabase<Result>(
  work: (database: Awaited<ReturnType<typeof openDB<SessionDatabase>>>) => Promise<Result>,
): Promise<Result> {
  const database = await openDB<SessionDatabase>('sysler-session', 1, {
    upgrade: (upgrading) => {
      upgrading.createObjectStore('session')
    },
  })
  try {
    return await work(database)
  } finally {
    database.close()
  }
}

export const deviceTokens: TokenStore = {
  read: () => withDatabase((database) => database.get('session', 'tokens')),
  write: (tokens) =>
    withDatabase(async (database) => {
      await database.put('session', tokens, 'tokens')
    }),
}
