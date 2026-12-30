import { t } from '@lingui/core/macro'
import type { ComponentProps } from 'react'
import { Pick } from './BulkBar'
import { Handle, useMovable } from './dragging'
import { mayEdit, TaskRow } from './TaskRow'

type RowProps = Omit<ComponentProps<typeof TaskRow>, 'rowRef' | 'rowClass' | 'rowStyle' | 'lands' | 'children'>

interface Props extends RowProps {
  readonly place: string
  readonly index?: number
  readonly places: readonly { readonly value: string; readonly name: string }[]
  readonly onMove: (place: string) => void
}

export function MovableTask({ place, index, places, onMove, ...row }: Props) {
  const canMove = mayEdit(row.state, row.task.project) && !row.selection.isOn
  if (!canMove) return <TaskRow {...row} />
  return <Movable {...row} place={place} places={places} onMove={onMove} {...(index === undefined ? {} : { index })} />
}

function Movable({ place, index, places, onMove, ...row }: Props) {
  const { task } = row
  const { ref, handleRef, className, style } = useMovable({ kind: 'card', id: task.id, name: task.title, place, index })
  return (
    <TaskRow {...row} rowRef={ref} rowClass={className} rowStyle={style} lands>
      <div className="moving">
        <Handle handleRef={handleRef} label={t`Drag ${task.title}`} />
        <span className="mover">
          <svg viewBox="0 0 16 10" aria-hidden="true">
            {[3, 8, 13].map((x) => (
              <circle key={x} cx={x} cy="5" r="1.4" />
            ))}
          </svg>
          <Pick
            name={t`Move to`}
            label={t`Move ${task.title} to`}
            options={places.filter(({ value }) => value !== place)}
            onPick={onMove}
          />
        </span>
      </div>
    </TaskRow>
  )
}
