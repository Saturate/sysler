import type { Action, Task } from '../api/schema'
import type { HouseholdState } from '../device/household'
import { dotColour } from '../look/colours'
import { addressOf } from '../screens/route'
import { describeRepeat, listed } from './describe'
import { dueLabel, lateBy } from './dates'
import { withVariables } from './style'
import { Tick } from './Tick'

export type Submit = (...actions: readonly Action[]) => void

interface Props {
  readonly task: Task
  readonly state: HouseholdState
  readonly day: string
  readonly zone: string
  readonly submit: Submit
}

export function mayEdit(state: HouseholdState, project: string): boolean {
  const role = state.projects.find(({ id }) => id === project)?.members[state.me?.id ?? '']
  return role === 'owner' || role === 'editor'
}

function peopleOf(task: Task, state: HouseholdState): string | undefined {
  if (task.assignees.length === 0) return undefined
  return `for ${listed(task.assignees.map((id) => (id === state.me?.id ? 'you' : (state.people.get(id) ?? 'someone'))))}`
}

export function TaskRow({ task, state, day, zone, submit }: Props) {
  const project = state.projects.find(({ id }) => id === task.project)
  const isDone = task.status.state === 'done'
  const late = task.due == null || isDone ? undefined : lateBy(task.due.date, day)
  const people = peopleOf(task, state)
  const isDisabled = !mayEdit(state, task.project)
  return (
    <li className={isDone ? 'task done' : 'task'}>
      <Tick
        label={task.title}
        isDone={isDone}
        isDisabled={isDisabled}
        onChange={(done) => {
          submit(
            done
              ? { type: 'complete_task', task: task.id, completed_at: new Date().toISOString() }
              : { type: 'reopen_task', task: task.id },
          )
        }}
      />
      <div className="body">
        <span className="name">
          <a href={addressOf({ screen: 'task', task: task.id })}>{task.title}</a>
        </span>
        <div className="meta">
          {project !== undefined && (
            <span className="proj">
              <i className="dot" style={withVariables({ '--d': dotColour(project.id) })} />
              {project.name}
            </span>
          )}
          {task.repeat != null && <span>{describeRepeat(task.repeat.rule)}</span>}
          {people !== undefined && <span>{people}</span>}
          {task.priority === 'high' && <span className="high">Important</span>}
        </div>
        {task.checklist.length > 0 && (
          <ul className="steps">
            {task.checklist.map((item) => (
              <li key={item.id} className={item.done ? 'done' : ''}>
                <Tick
                  label={item.text}
                  isDone={item.done}
                  isDisabled={isDisabled}
                  onChange={(done) => {
                    submit({ type: 'set_checklist_item_done', task: task.id, item: item.id, done })
                  }}
                />
                <span className="name">{item.text}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
      <span className={late === undefined ? 'when' : 'when late'}>
        {late ?? (task.due == null ? '' : dueLabel(task.due, day, zone))}
      </span>
    </li>
  )
}
