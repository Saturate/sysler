import { RequestRefused } from '../api/client'

export function reasonOf(error: unknown): string {
  if (error instanceof RequestRefused) return `That was not done: ${error.message}.`
  return 'That needs a connection. Try again when you are online.'
}
