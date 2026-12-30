declare const __ISSUER__: string
declare const __CLIENT_ID__: string
declare const __THEME__: string

declare module '*.po' {
  import type { Messages } from '@lingui/core'
  export const messages: Messages
}
