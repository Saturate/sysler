import { createHash } from 'node:crypto'
import { lingui } from '@lingui/vite-plugin'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'
import { THEMES, themeNamed } from './src/look/themes.ts'

const LOCAL_ISSUER = 'http://localhost:8444/auth/v1/'
const STYLES_OF_DND_KIT = [
  'sha256-P3zrZWkaCzrI/B9T0+WLFRTTY8rvTIfnbvP5TBI9Vgo=',
  'sha256-SfDhpoUh8n8QBrLBdpPf5XpqLkR4s4xgJpta7uPOpvY=',
  'sha256-YYLJe/bgx7gKdFc8dp3EM3/S8hpKeZs7JyhfBoZYPuk=',
]
const WORKER = 'worker.js'
const LOCAL_SERVER = 'http://127.0.0.1:8445'

function contentSecurityPolicy(issuer: string): Plugin {
  const policy = [
    "default-src 'none'",
    "script-src 'self' 'wasm-unsafe-eval'",
    `style-src 'self' ${STYLES_OF_DND_KIT.map((hash) => `'${hash}'`).join(' ')}`,
    "img-src 'self' data:",
    "font-src 'self'",
    `connect-src 'self' ${new URL(issuer).origin}`,
    "manifest-src 'self'",
    "worker-src 'self'",
    "base-uri 'none'",
    "form-action 'none'",
  ].join('; ')
  return {
    name: 'content-security-policy',
    apply: 'build',
    transformIndexHtml: () => [
      { tag: 'meta', attrs: { 'http-equiv': 'Content-Security-Policy', content: policy }, injectTo: 'head-prepend' },
    ],
  }
}

function appFilesForTheWorker(): Plugin {
  return {
    name: 'app-files-for-the-worker',
    apply: 'build',
    generateBundle: {
      order: 'post',
      handler(_, bundle) {
        const worker = bundle[WORKER]
        if (worker?.type !== 'chunk') throw new Error(`the build made no ${WORKER}`)
        if (worker.imports.length > 0) throw new Error(`${WORKER} cannot load ${worker.imports.join(', ')}`)
        const files = Object.values(bundle).filter(({ fileName }) => fileName !== WORKER)
        if (!files.some(({ fileName }) => fileName === 'index.html')) throw new Error('the build made no page')
        const hash = createHash('sha256')
        for (const file of files) hash.update(file.fileName).update(file.type === 'chunk' ? file.code : file.source)
        const paths = files.map(({ fileName }) => `/${fileName}`).filter((path) => path !== '/index.html')
        const list = JSON.stringify({ version: hash.digest('hex').slice(0, 16), paths })
        worker.code = worker.code.replaceAll('__APP_FILES__', () => list)
      },
    },
  }
}

const issuer = process.env['SYSLER_ISSUER'] ?? LOCAL_ISSUER
const theme = process.env['SYSLER_THEME'] ?? THEMES[0]
if (themeNamed(theme) === undefined) throw new Error(`SYSLER_THEME must be one of: ${THEMES.join(', ')}`)
const server = process.env['SYSLER_SERVER'] ?? LOCAL_SERVER
const toServer = { '/v1': server, '/dav': server, '/.well-known/caldav': server }

export default defineConfig({
  plugins: [react(), lingui({ macroTransform: true, failOnMissing: true }), contentSecurityPolicy(issuer), appFilesForTheWorker()],
  define: {
    __ISSUER__: JSON.stringify(issuer),
    __CLIENT_ID__: JSON.stringify(process.env['SYSLER_CLIENT_ID'] ?? 'sysler-web'),
    __THEME__: JSON.stringify(theme),
  },
  build: {
    target: 'es2024',
    assetsInlineLimit: 0,
    rolldownOptions: {
      input: { index: 'index.html', worker: 'src/worker/worker.ts' },
      output: { entryFileNames: ({ name }) => (name === 'worker' ? WORKER : 'assets/[name]-[hash].js') },
    },
  },
  server: { port: 5173, strictPort: true, proxy: toServer },
  preview: { port: 5173, strictPort: true, proxy: toServer, headers: { 'Content-Security-Policy': "frame-ancestors 'none'" } },
})
