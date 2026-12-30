import { defineConfig } from '@lingui/conf'
import { formatter } from '@lingui/format-po'

export default defineConfig({
  sourceLocale: 'en',
  locales: ['en', 'da'],
  catalogs: [{ path: '<rootDir>/src/words/{locale}', include: ['src'], exclude: ['src/worker/**', 'src/rules/built/**', '**/*.test.*'] }],
  format: formatter({ lineNumbers: false }),
})
