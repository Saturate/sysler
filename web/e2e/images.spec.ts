import { expect, test } from '@playwright/test'

const NEVER_FRAMED = "frame-ancestors 'none'"

for (const path of ['/', '/callback?code=made-up&state=made-up', '/worker.js', '/manifest.webmanifest']) {
  test(`${path} is checked for changes every time and cannot be framed`, async ({ request }) => {
    const reply = await request.get(path)
    expect(reply.status()).toBe(200)
    expect(reply.headers()).toMatchObject({
      'cache-control': 'no-cache',
      'content-security-policy': NEVER_FRAMED,
      'x-content-type-options': 'nosniff',
    })
  })
}

test('files with a hash in their name are kept, and still cannot be framed', async ({ request }) => {
  const page = await (await request.get('/')).text()
  const script = /\/assets\/[^"]+\.js/.exec(page)?.[0] ?? 'no script in the page'
  const reply = await request.get(script)
  expect(reply.status()).toBe(200)
  expect(reply.headers()).toMatchObject({
    'cache-control': 'public, max-age=31536000, immutable',
    'content-security-policy': NEVER_FRAMED,
  })
})

test('an address the app does not have is not found, and nothing keeps that answer', async ({ request }) => {
  for (const path of ['/made-up', '/assets/made-up.js', '/index.html/..%2f..%2fetc/passwd']) {
    const reply = await request.get(path)
    expect(reply.ok()).toBe(false)
    expect(reply.headers()['cache-control'] ?? 'none').not.toContain('immutable')
  }
})

test('calendar apps reach the server and not the web app', async ({ request }) => {
  const found = await request.fetch('/.well-known/caldav', { method: 'PROPFIND', maxRedirects: 0 })
  expect(found.status()).toBe(301)
  expect(found.headers()['location']).toBe('/dav/')
  for (const path of ['/dav', '/dav/', '/dav/calendars/']) {
    const options = await request.fetch(path, { method: 'OPTIONS' })
    expect(options.headers()['dav']).toContain('calendar-access')
    for (const method of ['PROPFIND', 'REPORT']) {
      const refused = await request.fetch(path, { method })
      expect(refused.status()).toBe(401)
      expect(refused.headers()['www-authenticate']).toContain('Basic')
    }
  }
})
