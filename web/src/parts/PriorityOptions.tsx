import { i18n, type MessageDescriptor } from '@lingui/core'
import { msg, t } from '@lingui/core/macro'
import type { Priority } from '../api/schema'
import { Flag } from './Flag'
import { Options } from './Options'

const PRIORITIES = ['high', 'normal', 'low'] as const satisfies readonly Priority[]
const PRIORITY_NAMES: Record<Priority, MessageDescriptor> = { high: msg`High`, normal: msg`Normal`, low: msg`Low` }

export function PriorityName({ priority }: { readonly priority: Priority }) {
  return (
    <>
      <Flag priority={priority} /> {i18n._(PRIORITY_NAMES[priority])}
    </>
  )
}

interface Props {
  readonly current: Priority
  readonly onPick: (priority: Priority) => void
}

export function PriorityOptions({ current, onPick }: Props) {
  return (
    <Options
      label={t`Priority`}
      current={current}
      options={PRIORITIES.map((id) => ({ id, name: <PriorityName priority={id} /> }))}
      onPick={(picked) => {
        const priority = PRIORITIES.find((known) => known === picked)
        if (priority !== undefined) onPick(priority)
      }}
    />
  )
}
