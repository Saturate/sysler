import { beforeEach, describe, expect, it, vi } from 'vitest'
import { openSession, type Provider, SignInFailed, SignInNeeded } from './session'
import type { Tokens } from './tokenStore'

const ISSUER = 'https://id.example.test/'
const provider: Provider = {
  issuer: new URL(ISSUER),
  clientId: 'sysler-web',
  redirectUri: 'https://sysler.example.test/callback',
}
const MINUTE = 60_000

interface MemoryStore {
  read(): Promise<Tokens | undefined>
  write(tokens: Tokens | undefined): Promise<void>
}

function memoryStore(tokens?: Tokens): MemoryStore {
  let kept = tokens
  return {
    read: () => Promise.resolve(kept),
    write: (next) => {
      kept = next
      return Promise.resolve()
    },
  }
}

function tokensExpiringIn(milliseconds: number): Tokens {
  return { access: 'old-access', refresh: 'old-refresh', expiresAt: Date.now() + milliseconds }
}

function json(body: object, status = 200): Response {
  return new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } })
}

function idToken(claims: object): string {
  const part = (value: object) => Buffer.from(JSON.stringify(value)).toString('base64url')
  return `${part({ alg: 'EdDSA' })}.${part(claims)}.${Buffer.from('signature').toString('base64url')}`
}

type TokenReply = (form: URLSearchParams) => Response | Promise<Response>

function signInServer(reply: TokenReply): URLSearchParams[] {
  const asked: URLSearchParams[] = []
  vi.stubGlobal('fetch', async (input: string | URL, init?: { readonly body?: URLSearchParams }) => {
    const address = String(input)
    if (address.endsWith('/.well-known/openid-configuration')) {
      return json({
        issuer: ISSUER,
        authorization_endpoint: `${ISSUER}authorize`,
        token_endpoint: `${ISSUER}token`,
        revocation_endpoint: `${ISSUER}revoke`,
        id_token_signing_alg_values_supported: ['EdDSA'],
        authorization_response_iss_parameter_supported: true,
      })
    }
    const form = new URLSearchParams(init?.body)
    asked.push(form)
    return address.endsWith('/revoke') ? new Response(null, { status: 200 }) : await reply(form)
  })
  return asked
}

function newTokens(): Response {
  return json({ access_token: 'new-access', refresh_token: 'new-refresh', token_type: 'Bearer', expires_in: 900 })
}

beforeEach(() => {
  const items = new Map<string, string>()
  vi.stubGlobal('sessionStorage', {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => items.set(key, value),
    removeItem: (key: string) => items.delete(key),
  })
})

describe('renewing', () => {
  it('uses the token it has until a minute before it expires, because renewing early ends the sign-in', async () => {
    const asked = signInServer(newTokens)
    const session = openSession(provider, memoryStore(tokensExpiringIn(2 * MINUTE)))
    expect(await session.accessToken()).toBe('old-access')
    expect(asked).toHaveLength(0)
  })

  it('renews in the last minute and keeps the new renewal token, because each one works once', async () => {
    const asked = signInServer(newTokens)
    const store = memoryStore(tokensExpiringIn(MINUTE / 2))
    expect(await openSession(provider, store).accessToken()).toBe('new-access')
    expect(asked[0]?.get('refresh_token')).toBe('old-refresh')
    expect(await store.read()).toMatchObject({ access: 'new-access', refresh: 'new-refresh' })
  })

  it('renews once when two tabs need it at the same moment', async () => {
    const asked = signInServer(newTokens)
    const store = memoryStore(tokensExpiringIn(0))
    const tabs = [openSession(provider, store), openSession(provider, store)]
    expect(await Promise.all(tabs.map((tab) => tab.accessToken()))).toEqual(['new-access', 'new-access'])
    expect(asked).toHaveLength(1)
  })

  it('asks for a new sign-in when the renewal is refused', async () => {
    signInServer(() => json({ error: 'invalid_grant' }, 400))
    const session = openSession(provider, memoryStore(tokensExpiringIn(0)))
    await expect(session.accessToken()).rejects.toBeInstanceOf(SignInNeeded)
  })

  it('stays signed in when the sign-in server is broken or out of reach', async () => {
    const replies: TokenReply[] = [() => json({ error: 'server_error' }, 503), () => Promise.reject(new TypeError('offline'))]
    for (const reply of replies) {
      signInServer(reply)
      const session = openSession(provider, memoryStore(tokensExpiringIn(0)))
      await expect(session.accessToken()).rejects.not.toBeInstanceOf(SignInNeeded)
      expect(await session.isSignedIn()).toBe(true)
    }
  })
})

describe('signing in', () => {
  async function start(nonceInReply?: string) {
    let nonce = ''
    const asked = signInServer(() =>
      json({
        access_token: 'first-access',
        refresh_token: 'first-refresh',
        token_type: 'Bearer',
        expires_in: 900,
        id_token: idToken({
          iss: ISSUER,
          aud: provider.clientId,
          sub: 'someone',
          nonce: nonceInReply ?? nonce,
          iat: Math.floor(Date.now() / 1000),
          exp: Math.floor(Date.now() / 1000) + 900,
        }),
      }),
    )
    const store = memoryStore()
    const session = openSession(provider, store)
    const address = await session.signInAddress()
    nonce = address.searchParams.get('nonce') ?? ''
    const back = (state: string) =>
      new URL(`${provider.redirectUri}?${new URLSearchParams({ code: 'the-code', state, iss: ISSUER }).toString()}`)
    return { asked, store, session, address, back, state: address.searchParams.get('state') ?? '' }
  }

  it('sends the person to sign in with a one-time challenge and comes back with tokens', async () => {
    const { asked, address, session, back, state } = await start()
    expect(address.searchParams.get('code_challenge_method')).toBe('S256')
    expect(address.search).not.toContain('verifier')
    await session.finishSignIn(back(state))
    expect(asked[0]?.get('code_verifier')).toBeTruthy()
    expect(await session.accessToken()).toBe('first-access')
  })

  it('refuses an answer to a sign-in that was started somewhere else', async () => {
    const { session, back, state, asked } = await start()
    await expect(session.finishSignIn(back('another-state'))).rejects.toThrow()
    await expect(session.finishSignIn(back(state))).rejects.toBeInstanceOf(SignInFailed)
    expect(asked).toHaveLength(0)
    expect(await session.isSignedIn()).toBe(false)
  })

  it('refuses an identity made for another sign-in', async () => {
    const { session, back, state } = await start('another-nonce')
    await expect(session.finishSignIn(back(state))).rejects.toThrow()
    expect(await session.isSignedIn()).toBe(false)
  })
})

it('asks who it is when nobody is signed in here, so the next person is not let in as the last one', async () => {
  signInServer(newTokens)
  const nobody = await openSession(provider, memoryStore()).signInAddress()
  expect(nobody.searchParams.get('prompt')).toBe('login')
  const ranOut = await openSession(provider, memoryStore(tokensExpiringIn(0))).signInAddress()
  expect(ranOut.searchParams.has('prompt')).toBe(false)
})

describe('signing out', () => {
  function device(tokens: Tokens) {
    const store = memoryStore(tokens)
    return { store, clear: () => store.write(undefined) }
  }

  it('ends the renewal token at the sign-in server', async () => {
    const asked = signInServer(newTokens)
    const { store, clear } = device(tokensExpiringIn(5 * MINUTE))
    expect(await openSession(provider, store).signOut(clear)).toEqual({ serverTold: true })
    expect(asked[0]?.get('token')).toBe('old-refresh')
    expect(await store.read()).toBeUndefined()
  })

  it('waits for a renewal that is under way, so no working token is left behind', async () => {
    let answer: (reply: Response) => void = () => undefined
    const asked = signInServer(
      () =>
        new Promise<Response>((resolve) => {
          answer = resolve
        }),
    )
    const { store, clear } = device(tokensExpiringIn(0))
    const session = openSession(provider, store)
    const renewing = session.accessToken()
    await vi.waitFor(() => {
      expect(asked).toHaveLength(1)
    })
    const leaving = session.signOut(clear)
    answer(newTokens())
    await Promise.all([renewing, leaving])
    expect(asked[1]?.get('token')).toBe('new-refresh')
    expect(await store.read()).toBeUndefined()
  })

  it('does not touch the device for a request that comes after', async () => {
    signInServer(newTokens)
    const { store, clear } = device(tokensExpiringIn(5 * MINUTE))
    const session = openSession(provider, store)
    await session.signOut(clear)
    const read = vi.spyOn(store, 'read')
    await expect(session.accessToken()).rejects.toBeInstanceOf(SignInNeeded)
    expect(read).not.toHaveBeenCalled()
  })

  it('clears the device even when the sign-in server is out of reach', async () => {
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('offline')))
    const { store, clear } = device(tokensExpiringIn(5 * MINUTE))
    expect(await openSession(provider, store).signOut(clear)).toEqual({ serverTold: false })
    expect(await store.read()).toBeUndefined()
  })
})
