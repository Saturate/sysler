import { lingui } from '@lingui/vite-plugin'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [lingui({ macroTransform: true, failOnMissing: true })],
  define: { __ISSUER__: '"https://id.example.test/"', __CLIENT_ID__: '"sysler-web"', __THEME__: '"freesia"' },
  test: { setupFiles: ['src/look/speakEnglish.ts'], include: ['src/**/*.test.{ts,tsx}'], restoreMocks: true, unstubGlobals: true },
})
