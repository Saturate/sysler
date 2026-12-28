import { expect, it, vi } from 'vitest'
import { SignInNeeded } from '../session/session'
import { connect, dataOf, RequestRefused } from './client'

const session = { accessToken: () => Promise.resolve('the-token') }

function answering(status: number, body: object) {
  const fetched = vi.fn<(request: Request) => Promise<Response>>(() =>
    Promise.resolve(new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } })),
  )
  vi.stubGlobal('fetch', fetched)
  return fetched
}

it('sends the token in a header and never in the address', async () => {
  const fetched = answering(200, [])
  await dataOf(connect(session, 'https://sysler.example.test').GET('/v1/projects'))
  const request = fetched.mock.calls[0]?.[0]
  expect(request?.headers.get('authorization')).toBe('Bearer the-token')
  expect(request?.url).not.toContain('the-token')
})

it('asks for a new sign-in when the server does not accept the token', async () => {
  answering(401, { error: 'unauthorized', message: 'sign in' })
  await expect(dataOf(connect(session, 'https://sysler.example.test').GET('/v1/projects'))).rejects.toBeInstanceOf(
    SignInNeeded,
  )
})

it('passes on why the server refused', async () => {
  answering(403, { error: 'missing_scope', message: 'sysler:read is needed' })
  const refused = dataOf(connect(session, 'https://sysler.example.test').GET('/v1/projects'))
  await expect(refused).rejects.toBeInstanceOf(RequestRefused)
  await expect(refused).rejects.toMatchObject({ code: 'missing_scope' })
})
