import { defineConfig, devices } from '@playwright/test'

const APP = 'http://localhost:5173'
const SERVER = '127.0.0.1:8447'
const NEEDS_NOTIFICATIONS = 'reminders.spec.ts'
const PUSH_KEY = '7c'.repeat(32)
const DATABASE = 'postgres://sysler:sysler@127.0.0.1:55434/sysler_browser_tests'
const NEEDS_IMAGES = 'images.spec.ts'
const TESTS_IMAGES = process.env['SYSLER_IMAGES'] === 'yes'
const IS_ON_GITHUB = process.env['GITHUB_ACTIONS'] === 'true'
const EMPTY_DATABASE = `set -a && . ./.env && DATABASE_URL=${DATABASE} && LISTEN_ADDRESS=${SERVER} && PUSH_KEY=${PUSH_KEY} && PUSH_CONTACT=${APP.replace('http:', 'https:')} && set +a && cargo sqlx database drop -y --force && cargo sqlx database create`

const images = {
  name: 'images',
  command: `${EMPTY_DATABASE} && docker compose -f images/compose.yaml up --force-recreate --abort-on-container-exit`,
  cwd: '..',
  url: `${APP}/healthz`,
  gracefulShutdown: { signal: 'SIGTERM', timeout: 15_000 },
} as const

const development = [
  {
    name: 'server',
    command: `${EMPTY_DATABASE} && ./target/debug/server`,
    cwd: '..',
    url: `http://${SERVER}/healthz`,
    gracefulShutdown: { signal: 'SIGTERM', timeout: 2000 },
  },
  { name: 'app', command: 'pnpm preview', url: APP, env: { SYSLER_SERVER: `http://${SERVER}` } },
] as const

export default defineConfig({
  testDir: 'e2e',
  timeout: 60_000,
  workers: IS_ON_GITHUB ? 2 : 4,
  use: { baseURL: APP, timezoneId: 'Europe/Copenhagen', trace: 'off', actionTimeout: 5000 },
  projects: [
    {
      name: 'chromium',
      use: devices['Desktop Chrome'],
      testIgnore: TESTS_IMAGES ? NEEDS_NOTIFICATIONS : [NEEDS_NOTIFICATIONS, NEEDS_IMAGES],
    },
    {
      name: 'chromium-with-notifications',
      use: { ...devices['Desktop Chrome'], channel: 'chromium' },
      testMatch: NEEDS_NOTIFICATIONS,
    },
    { name: 'webkit', use: devices['iPhone 15'], testIgnore: NEEDS_IMAGES },
  ],
  webServer: TESTS_IMAGES ? images : [...development],
})
