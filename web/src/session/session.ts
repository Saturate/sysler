import * as oauth from 'oauth4webapi'
import type { Tokens, TokenStore } from './tokenStore'

export interface Provider {
  readonly issuer: URL
  readonly clientId: string
  readonly redirectUri: string
}

export interface Session {
  isSignedIn(): Promise<boolean>
  signInAddress(): Promise<URL>
  finishSignIn(returnedTo: URL): Promise<void>
  accessToken(): Promise<string>
  signOut(clearDevice: () => Promise<void>): Promise<{ readonly serverTold: boolean }>
}

export class SignInNeeded extends Error {
  override readonly name = 'SignInNeeded'
}

export class SignInFailed extends Error {
  override readonly name = 'SignInFailed'
}

const SCOPES = 'openid profile email sysler:read sysler:write sysler:share sysler:calendar'
const RENEW_BEFORE_EXPIRY_MS = 60_000
const ANSWER_WITHIN_MS = 10_000
const RENEWAL_LOCK = 'sysler-renew'
const VERIFIER = 'sysler-sign-in-verifier'
const STATE = 'sysler-sign-in-state'
const NONCE = 'sysler-sign-in-nonce'

function isRunningOut(tokens: Tokens): boolean {
  return Date.now() >= tokens.expiresAt - RENEW_BEFORE_EXPIRY_MS
}

export function openSession(provider: Provider, store: TokenStore): Session {
  const client: oauth.Client = { client_id: provider.clientId }
  // eslint-disable-next-line @typescript-eslint/no-deprecated -- the local sign-in server has no TLS; only localhost is let through
  const allowInsecure = { [oauth.allowInsecureRequests]: provider.issuer.hostname === 'localhost' }
  const options = () => ({ ...allowInsecure, signal: AbortSignal.timeout(ANSWER_WITHIN_MS) })
  let ended = false
  let discovered: Promise<oauth.AuthorizationServer> | undefined

  function discover(): Promise<oauth.AuthorizationServer> {
    discovered ??= oauth
      .discoveryRequest(provider.issuer, options())
      .then((response) => oauth.processDiscoveryResponse(provider.issuer, response))
      .catch((error: unknown) => {
        discovered = undefined
        throw error
      })
    return discovered
  }

  function toTokens(reply: oauth.TokenEndpointResponse): Tokens {
    if (reply.refresh_token === undefined || reply.expires_in === undefined) {
      throw new SignInFailed('the sign-in server did not send a token that can be renewed')
    }
    return {
      access: reply.access_token,
      refresh: reply.refresh_token,
      expiresAt: Date.now() + reply.expires_in * 1000,
    }
  }

  async function renew(): Promise<Tokens> {
    const current = await store.read()
    if (current === undefined) throw new SignInNeeded()
    if (!isRunningOut(current)) return current
    const server = await discover()
    const response = await oauth.refreshTokenGrantRequest(server, client, oauth.None(), current.refresh, options())
    try {
      const renewed = toTokens(await oauth.processRefreshTokenResponse(server, client, response))
      await store.write(renewed)
      return renewed
    } catch (error) {
      if (error instanceof oauth.ResponseBodyError) throw new SignInNeeded()
      throw error
    }
  }

  async function endRenewal(tokens: Tokens | undefined): Promise<void> {
    if (tokens === undefined) return
    const server = await discover()
    const response = await oauth.revocationRequest(server, client, oauth.None(), tokens.refresh, options())
    await oauth.processRevocationResponse(response)
  }

  return {
    async isSignedIn() {
      return (await store.read()) !== undefined
    },

    async signInAddress() {
      const server = await discover()
      if (server.authorization_endpoint === undefined) throw new SignInFailed('the sign-in server has no sign-in page')
      const verifier = oauth.generateRandomCodeVerifier()
      const state = oauth.generateRandomState()
      const nonce = oauth.generateRandomNonce()
      sessionStorage.setItem(VERIFIER, verifier)
      sessionStorage.setItem(STATE, state)
      sessionStorage.setItem(NONCE, nonce)
      const address = new URL(server.authorization_endpoint)
      address.search = new URLSearchParams({
        client_id: provider.clientId,
        redirect_uri: provider.redirectUri,
        response_type: 'code',
        scope: SCOPES,
        code_challenge: await oauth.calculatePKCECodeChallenge(verifier),
        code_challenge_method: 'S256',
        state,
        nonce,
      }).toString()
      if ((await store.read()) === undefined) address.searchParams.set('prompt', 'login')
      return address
    },

    async finishSignIn(returnedTo) {
      const verifier = sessionStorage.getItem(VERIFIER)
      const state = sessionStorage.getItem(STATE)
      const nonce = sessionStorage.getItem(NONCE)
      for (const key of [VERIFIER, STATE, NONCE]) sessionStorage.removeItem(key)
      if (verifier === null || state === null || nonce === null) {
        throw new SignInFailed('this sign-in was not started here')
      }
      const server = await discover()
      const code = oauth.validateAuthResponse(server, client, returnedTo, state)
      const response = await oauth.authorizationCodeGrantRequest(
        server,
        client,
        oauth.None(),
        code,
        provider.redirectUri,
        verifier,
        options(),
      )
      const reply = await oauth.processAuthorizationCodeResponse(server, client, response, {
        expectedNonce: nonce,
        requireIdToken: true,
      })
      await store.write(toTokens(reply))
    },

    async accessToken() {
      if (ended) throw new SignInNeeded()
      const current = await store.read()
      if (current === undefined) throw new SignInNeeded()
      if (!isRunningOut(current)) return current.access
      const renewed = await navigator.locks.request(RENEWAL_LOCK, renew)
      return renewed.access
    },

    async signOut(clearDevice) {
      return await navigator.locks.request(RENEWAL_LOCK, async () => {
        const current = ended ? undefined : await store.read()
        ended = true
        const serverTold = await endRenewal(current).then(
          () => true,
          () => false,
        )
        await clearDevice()
        return { serverTold }
      })
    },
  }
}
