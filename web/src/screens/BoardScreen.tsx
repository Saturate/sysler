import { i18n } from '@lingui/core'
import { msg, t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { type ReactNode, useState } from 'react'
import type { Project, Task } from '../api/schema'
import type { Household, HouseholdState } from '../device/household'
import { BulkBar } from '../parts/BulkBar'
import { Dragging, DropPlace, Handle, useMovable } from '../parts/dragging'
import type { Spot } from '../parts/makingRoom'
import { MovableTask } from '../parts/MovableTask'
import { Drawn } from '../parts/Drawn'
import { QuickAdd } from '../parts/QuickAdd'
import { useSelection } from '../parts/selection'
import { withVariables } from '../parts/style'
import { mayEdit, type Save, type Submit, TaskRow } from '../parts/TaskRow'
import { useClock } from '../parts/useClock'
import { Page } from './Page'
import { type Lane, lanesOf, moveColumn, placeCards, spotIn } from './placing'
import { addressOf } from './route'

const DONE_SHOWN = 10
const NO_COLUMN = 'none'
const COLUMNS = 'columns'
const NO_ROOM = msg`There is no room left between those cards. Move one of them first.`

interface Props {
  readonly id: string | undefined
  readonly household: Household
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly save: Save
  readonly explain: (trouble: string) => void
  readonly notices: ReactNode
}

export function BoardScreen({ id, ...rest }: Props) {
  const { state, notices } = rest
  const projects = state.projects.filter(({ archived }) => !archived)
  const project = id === undefined ? projects[0] : state.projects.find((one) => one.id === id)
  if (project === undefined) {
    return (
      <Page name="boards" title={t`Boards`} notices={notices}>
        <h1>{id === undefined ? t`No projects yet` : t`This project is not here`}</h1>
        <p>
          {id === undefined
            ? t`A project holds tasks that belong together, like home, work or a trip.`
            : t`It was removed, or it is not shared with you.`}
        </p>
        <p>
          <a href={addressOf({ screen: 'new-project' })}><Trans>Create a project</Trans></a>
        </p>
      </Page>
    )
  }
  return (
    <Page name="boards" title={project.name} notices={notices}>
      <h1><Drawn text={project.name} /></h1>
      {projects.length > 1 && (
        <nav className="switch" aria-label={t`Projects`}>
          {projects.map((one) => (
            <a
              key={one.id}
              href={addressOf({ screen: 'board', project: one.id })}
              aria-current={one.id === project.id ? 'page' : undefined}
            >
              <Drawn text={one.name} />
            </a>
          ))}
        </nav>
      )}
      <p className="links">
        <a href={addressOf({ screen: 'project', project: project.id })}><Trans>Project settings</Trans></a>
        <a className="narrow" href={addressOf({ screen: 'new-project' })}>
          <Trans>New project</Trans>
        </a>
      </p>
      <ProjectBoard key={project.id} project={project} {...rest} />
    </Page>
  )
}

const keyOf = ({ column }: Lane) => column ?? NO_COLUMN

function ProjectBoard({ project, household, state, zone, submit, save, explain }: Omit<Props, 'id'> & { project: Project }) {
  const { day } = useClock(zone)
  const selection = useSelection()
  const [isAllDoneShown, setIsAllDoneShown] = useState(false)
  const lanes = lanesOf(project, state.tasks)
  const places = lanes.map((lane) => ({ value: keyOf(lane), name: lane.name }))
  const named = lanes.flatMap(({ column, name }) => (column === null ? [] : [{ id: column, name }]))
  const isEditable = mayEdit(state, project.id) && !project.archived
  const row = { state, day, zone, submit, selection, isProjectShown: false, isCard: true }

  async function move(chosen: readonly Task[], { place, before }: Spot): Promise<void> {
    const lane = lanes.find((one) => keyOf(one) === place)
    if (lane === undefined) return
    const tasks = lanes.flatMap(({ open, done }) => [...open, ...done]).filter((task) => chosen.includes(task))
    const { others, position } = spotIn(lane.open, tasks, before)
    const actions = placeCards(tasks, lane.column, others, position, new Date().toISOString())
    if (actions === undefined) explain(i18n._(NO_ROOM))
    else await save(...actions)
  }

  async function drop(id: string, spot: Spot): Promise<void> {
    if (spot.place === COLUMNS) {
      const ids = named.map((column) => column.id)
      await save(...moveColumn(project, ids.indexOf(id), ids.indexOf(spot.before ?? id)))
      return
    }
    const task = state.tasks.find((one) => one.id === id)
    if (task !== undefined) await move([task], spot)
  }

  const order = [
    ...lanes.map((lane) => ({ place: keyOf(lane), items: lane.open.map((task) => task.id) })),
    { place: COLUMNS, items: named.map((column) => column.id) },
  ]

  function atTheEndOf(lane: Lane) {
    const { columns, done_column } = project.board
    const firstOpen = named.find((column) => column.id !== done_column && column.id in columns)
    const placement = { column: firstOpen?.id ?? null, rank: '' }
    return (task: string) =>
      placeCards([{ id: task, placement }], lane.column, lane.open, lane.open.length, new Date().toISOString()) ?? []
  }

  return (
    <Dragging order={order} onDrop={drop}>
      {isEditable && (
        <BulkBar
          selection={selection}
          state={state}
          zone={zone}
          submit={submit}
          columns={named}
          onColumn={(tasks, place) => {
            void move(tasks, { place })
          }}
        />
      )}
      <div className="board" style={withVariables({ '--n': lanes.length })}>
        {lanes.map((lane) => (
          <Column
            key={keyOf(lane)}
            lane={lane}
            index={named.findIndex((column) => column.id === lane.column)}
            isMovable={isEditable && lane.column !== null && named.length > 1 && !selection.isOn}
          >
            {isEditable && lane.column !== project.board.done_column && (
              <QuickAdd
                household={household}
                state={state}
                projects={[project]}
                today={day}
                dueWithoutDate={null}
                label={t`Add a task to ${lane.name}`}
                alsoFor={atTheEndOf(lane)}
                zone={zone}
                submit={submit}
              />
            )}
            <ul>
              {lane.open.map((task, index) => (
                <MovableTask
                  key={task.id}
                  task={task}
                  {...row}
                  place={keyOf(lane)}
                  index={index}
                  places={places}
                  onMove={(place) => {
                    void move([task], { place })
                  }}
                />
              ))}
              {lane.done.slice(0, isAllDoneShown ? undefined : DONE_SHOWN).map((task) => (
                <TaskRow key={task.id} task={task} {...row} />
              ))}
            </ul>
            {!isAllDoneShown && lane.done.length > DONE_SHOWN && (
              <button
                type="button"
                className="quiet"
                onClick={() => {
                  setIsAllDoneShown(true)
                }}
              >
                <ShowAllDone count={lane.done.length} />
              </button>
            )}
          </Column>
        ))}
      </div>
    </Dragging>
  )
}

function ShowAllDone({ count }: { readonly count: number }) {
  return <Trans>Show all {count} that are done</Trans>
}

interface ColumnProps {
  readonly lane: Lane
  readonly index: number
  readonly isMovable: boolean
  readonly children: ReactNode
}

function Column({ isMovable, ...column }: ColumnProps) {
  return isMovable ? (
    <MovableColumn {...column} />
  ) : (
    <DropPlace place={keyOf(column.lane)} name={column.lane.name} className="column" slides={keyOf(column.lane)}>
      <h2>
        <ColumnName lane={column.lane} />
      </h2>
      {column.children}
    </DropPlace>
  )
}

function MovableColumn({ lane, index, children }: Omit<ColumnProps, 'isMovable'>) {
  const { name } = lane
  const id = keyOf(lane)
  const { ref, handleRef, className, style } = useMovable({ kind: 'column', id, name, place: COLUMNS, index })
  return (
    <DropPlace place={id} name={name} className={`column ${className}`} sectionRef={ref} style={style} slides={id} lands>
      <h2 className="grip">
        <ColumnName lane={lane} />
        <Handle handleRef={handleRef} label={t`Drag the column ${name}`} />
      </h2>
      {children}
    </DropPlace>
  )
}

function ColumnName({ lane }: { readonly lane: Lane }) {
  return (
    <>
      <Drawn text={lane.name} />
      {lane.open.length > 0 && (
        <span className="count" aria-hidden="true">
          {lane.open.length}
        </span>
      )}
    </>
  )
}
