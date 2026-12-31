import { Flag as FlagIcon } from 'lucide-react'
import type { Priority } from '../api/schema'

export function Flag({ priority }: { readonly priority: Priority }) {
  return <FlagIcon className={`sign ${priority}-flag`} />
}
