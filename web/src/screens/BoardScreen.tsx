import { type ReactNode, useState } from 'react'
import type { Project, Task } from '../api/schema'
import type { Household, HouseholdState } from '../device/household'
import { BulkBar } from '../parts/BulkBar'
import { Dragging, DropPlace, type Spot } from '../parts/dragging'
import { MovableTask } from '../parts/MovableTask'
import { QuickAdd } from '../parts/QuickAdd'
import { useSelection } from '../parts/selection'
import { withVariables } from '../parts/style'
import { mayEdit, type Submit, TaskRow } from '../parts/TaskRow'
import { useClock } from '../parts/useClock'
import { Page } from './Page'
import { type Lane, lanesOf, placeCards, spotIn } from './placing'
import { addressOf } from './route'

const DONE_SHOWN = 10
const NO_COLUMN = 'none'
const NO_ROOM = 'There is no room left between those cards. Move one of them first.'

interface Props {
  readonly id: string | undefined
  readonly household: Household
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly explain: (trouble: string) => void
  readonly notices: ReactNode
}

export function BoardScreen({ id, ...rest }: Props) {
  const { state, notices } = rest
  const projects = state.projects.filter(({ archived }) => !archived)
  const project = id === undefined ? projects[0] : state.projects.find((one) => one.id === id)
  if (project === undefined) {
    return (
      <Page name="boards" title="Boards" notices={notices}>
        <h1>{id === undefined ? 'No projects yet' : 'This project is not here'}</h1>
        <p>
          {id === undefined
            ? 'A project holds tasks that belong together, like the household or work.'
            : 'It was removed, or it is not shared with you.'}
        </p>
        <p>
          <a href={addressOf({ screen: 'new-project' })}>Create a project</a>
        </p>
      </Page>
    )
  }
  return (
    <Page name="boards" title={project.name} notices={notices}>
      <h1>{project.name}</h1>
      {projects.length > 1 && (
        <nav className="switch" aria-label="Projects">
          {projects.map((one) => (
            <a
              key={one.id}
              href={addressOf({ screen: 'board', project: one.id })}
              aria-current={one.id === project.id ? 'page' : undefined}
            >
              {one.name}
            </a>
          ))}
        </nav>
      )}
      <p className="links">
        <a href={addressOf({ screen: 'project', project: project.id })}>Project settings</a>
        <a className="next" href={addressOf({ screen: 'new-project' })}>
          New project
        </a>
      </p>
      <ProjectBoard key={project.id} project={project} {...rest} />
    </Page>
  )
}

const keyOf = ({ column }: Lane) => column ?? NO_COLUMN

function ProjectBoard({ project, household, state, zone, submit, explain }: Omit<Props, 'id'> & { project: Project }) {
  const { day } = useClock(zone)
  const selection = useSelection()
  const [isAllDoneShown, setIsAllDoneShown] = useState(false)
  const lanes = lanesOf(project, state.tasks)
  const places = lanes.map((lane) => ({ value: keyOf(lane), name: lane.name }))
  const named = lanes.flatMap(({ column, name }) => (column === null ? [] : [{ id: column, name }]))
  const isEditable = mayEdit(state, project.id) && !project.archived
  const row = { state, day, zone, submit, selection, isProjectShown: false, isCard: true }

  function move(chosen: readonly Task[], { place, before }: Spot) {
    const lane = lanes.find((one) => keyOf(one) === place)
    if (lane === undefined) return
    const tasks = lanes.flatMap(({ open, done }) => [...open, ...done]).filter((task) => chosen.includes(task))
    const { others, position } = spotIn(lane.open, tasks, before)
    const actions = placeCards(tasks, lane.column, others, position, new Date().toISOString())
    if (actions === undefined) explain(NO_ROOM)
    else submit(...actions)
  }

  function atTheEndOf(lane: Lane) {
    const { columns, done_column } = project.board
    const firstOpen = named.find((column) => column.id !== done_column && column.id in columns)
    const placement = { column: firstOpen?.id ?? null, rank: '' }
    return (task: string) =>
      placeCards([{ id: task, placement }], lane.column, lane.open, lane.open.length, new Date().toISOString()) ?? []
  }

  return (
    <Dragging
      onDrop={(id, spot) => {
        const task = state.tasks.find((one) => one.id === id)
        if (task !== undefined) move([task], spot)
      }}
    >
      {isEditable && (
        <BulkBar
          selection={selection}
          state={state}
          zone={zone}
          submit={submit}
          columns={named}
          onColumn={(tasks, place) => {
            move(tasks, { place })
          }}
        />
      )}
      <div className="board" style={withVariables({ '--n': lanes.length })}>
        {lanes.map((lane) => (
          <DropPlace key={keyOf(lane)} place={keyOf(lane)} name={lane.name} className="column">
            <h2>
              {lane.name}
              {lane.open.length > 0 && (
                <span className="count" aria-hidden="true">
                  {lane.open.length}
                </span>
              )}
            </h2>
            {isEditable && lane.column !== project.board.done_column && (
              <QuickAdd
                household={household}
                projects={[project]}
                today={day}
                dueWithoutDate={null}
                label={`Add a task to ${lane.name}`}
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
                    move([task], { place })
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
                Show all {lane.done.length} that are done
              </button>
            )}
          </DropPlace>
        ))}
      </div>
    </Dragging>
  )
}
