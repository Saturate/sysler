import type { Priority } from '../api/schema'

export function Flag({ priority }: { readonly priority: Priority }) {
  return (
    <svg className={`flag ${priority}-flag`} viewBox="0 0 12 14" aria-hidden="true">
      <path d="M2 13V1.5h8.5L8.3 4.8l2.2 3.2H2" />
    </svg>
  )
}
