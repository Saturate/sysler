import { defineConfig } from 'vitest/config'

export default defineConfig({
  define: { __ISSUER__: '"https://id.example.test/"', __CLIENT_ID__: '"sysler-web"', __THEME__: '"freesia"' },
  test: { include: ['src/**/*.test.{ts,tsx}'], restoreMocks: true, unstubGlobals: true },
})
