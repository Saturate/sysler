import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'

const LOCAL_ISSUER = 'http://localhost:8444/auth/v1/'
const LOCAL_SERVER = 'http://127.0.0.1:8445'

function contentSecurityPolicy(issuer: string): Plugin {
  const policy = [
    "default-src 'none'",
    "script-src 'self' 'wasm-unsafe-eval'",
    "style-src 'self'",
    "img-src 'self'",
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

const issuer = process.env['SYSLER_ISSUER'] ?? LOCAL_ISSUER
const toServer = { '/v1': process.env['SYSLER_SERVER'] ?? LOCAL_SERVER }

export default defineConfig({
  plugins: [react(), contentSecurityPolicy(issuer)],
  define: {
    __ISSUER__: JSON.stringify(issuer),
    __CLIENT_ID__: JSON.stringify(process.env['SYSLER_CLIENT_ID'] ?? 'sysler-web'),
  },
  build: { target: 'es2024', assetsInlineLimit: 0 },
  server: { port: 5173, strictPort: true, proxy: toServer },
  preview: { port: 5173, strictPort: true, proxy: toServer, headers: { 'Content-Security-Policy': "frame-ancestors 'none'" } },
})
