import { t } from '@lingui/core/macro'
import createClient, { type Client } from 'openapi-fetch'
import { type Session, SignInNeeded } from '../session/session'
import type { ErrorCode, paths } from './schema'

export type Api = Client<paths>

export class RequestRefused extends Error {
  override readonly name = 'RequestRefused'
  readonly code: ErrorCode | undefined

  constructor(code: ErrorCode | undefined, message: string) {
    super(message)
    this.code = code
  }
}

export function connect(session: Pick<Session, 'accessToken'>, baseUrl: string): Api {
  const api = createClient<paths>({ baseUrl, credentials: 'omit' })
  api.use({
    async onRequest({ request }) {
      request.headers.set('authorization', `Bearer ${await session.accessToken()}`)
      return request
    },
    onResponse({ response }) {
      if (response.status === 401) throw new SignInNeeded()
    },
  })
  return api
}

interface Reply<Data> {
  readonly data?: Data
  readonly error?: { readonly error: ErrorCode; readonly message: string } | undefined
  readonly response: Response
}

export async function dataOf<Data>(reply: Promise<Reply<Data>>): Promise<Data> {
  const { data, error, response } = await reply
  const { status } = response
  if (data === undefined) {
    throw new RequestRefused(error?.error, error?.message ?? t`the server answered ${status}`)
  }
  return data
}
