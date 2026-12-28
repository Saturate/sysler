import { defineConfig, devices } from '@playwright/test'

const APP = 'http://localhost:5173'
const SERVER = '127.0.0.1:8447'
const DATABASE = 'postgres://sysler:sysler@127.0.0.1:55434/sysler_browser_tests'

export default defineConfig({
  testDir: 'e2e',
  timeout: 15_000,
  workers: 4,
  use: { baseURL: APP, timezoneId: 'Europe/Copenhagen', trace: 'off', actionTimeout: 5000 },
  projects: [
    { name: 'chromium', use: devices['Desktop Chrome'] },
    { name: 'webkit', use: devices['iPhone 15'] },
  ],
  webServer: [
    {
      name: 'server',
      command: `set -a && . ./.env && DATABASE_URL=${DATABASE} && LISTEN_ADDRESS=${SERVER} && set +a && cargo sqlx database drop -y --force && cargo sqlx database create && ./target/debug/server`,
      cwd: '..',
      url: `http://${SERVER}/healthz`,
      gracefulShutdown: { signal: 'SIGTERM', timeout: 2000 },
    },
    { name: 'app', command: 'pnpm preview', url: APP, env: { SYSLER_SERVER: `http://${SERVER}` } },
  ],
})
