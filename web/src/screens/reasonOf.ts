import { t } from '@lingui/core/macro'
import { RequestRefused } from '../api/client'

export function reasonOf(error: unknown): string {
  if (error instanceof RequestRefused) {
    const reason = error.message
    return t`That was not done: ${reason}.`
  }
  return t`That needs a connection. Try again when you are online.`
}
