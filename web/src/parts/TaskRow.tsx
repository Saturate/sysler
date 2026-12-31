import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import type { CSSProperties, ReactNode, Ref } from 'react'
import type { Action, Project, Task } from '../api/schema'
import type { HouseholdState } from '../device/household'
import { dotColour } from '../look/colours'
import { addressOf } from '../screens/route'
import { describeRepeat, listed } from './describe'
import { dueLabel, lateBy } from './dates'
import { Drawn } from './Drawn'
import { Faces } from './Faces'
import { canChange, nameInText, nextInTurn } from './people'
import type { Selection } from './selection'
import { withVariables } from './style'
import { Tick } from './Tick'

export type Submit = (...actions: readonly Action[]) => void
export type Save = (...actions: readonly Action[]) => Promise<void>

interface Props {
  readonly task: Task
  readonly state: HouseholdState
  readonly day: string
  readonly zone: string
  readonly submit: Submit
  readonly selection: Selection
  readonly isProjectShown?: boolean
  readonly isCard?: boolean
  readonly rowRef?: Ref<HTMLLIElement>
  readonly rowClass?: string
  readonly rowStyle?: CSSProperties
  readonly lands?: boolean
  readonly children?: ReactNode
}

export function mayEdit(state: HouseholdState, project: string): boolean {
  const found = state.projects.find(({ id }) => id === project)
  return found !== undefined && canChange(found, state.me?.id ?? '')
}

function peopleOf(task: Task, project: Project | undefined, state: HouseholdState): string | undefined {
  if (task.assignees.length === 0) return undefined
  const names = listed(task.assignees.map((id) => nameInText(id, state)))
  const turns = task.repeat?.turns
  const next = turns == null || project === undefined ? undefined : nextInTurn(turns, project)
  if (next === undefined) return t`for ${names}`
  const then = nameInText(next, state)
  return t`for ${names}, then ${then}`
}

export function TaskRow(props: Props) {
  const { task, state, day, zone, submit, selection, isProjectShown = true, isCard = false, rowRef, rowClass = '', rowStyle, lands = false, children } = props
  const project = state.projects.find(({ id }) => id === task.project)
  const { title } = task
  const isDone = task.status.state === 'done'
  const late = task.due == null || isDone ? undefined : lateBy(task.due.date, day)
  const people = peopleOf(task, project, state)
  const isDisabled = !mayEdit(state, task.project)
  const when = (
    <span className={late === undefined ? 'when' : 'when late'}>
      {late ?? (task.due == null ? '' : dueLabel(task.due, day, zone))}
    </span>
  )

  return (
    <li
      ref={rowRef}
      className={`task ${isDone ? 'done' : ''} ${rowClass}`}
      style={rowStyle}
      data-slides={task.id}
      data-lands={lands ? '' : undefined}
    >
      {selection.isOn ? (
        <input
          type="checkbox"
          className="select"
          aria-label={t`Select ${title}`}
          checked={selection.ids.has(task.id)}
          disabled={isDisabled}
          onChange={() => {
            selection.toggle(task.id)
          }}
        />
      ) : (
        <Tick
          label={task.title}
          isDone={isDone}
          doneAt={task.status.state === 'done' ? task.status.at : undefined}
          isDisabled={isDisabled}
          onChange={(done) => {
            submit(
              done
                ? { type: 'complete_task', task: task.id, completed_at: new Date().toISOString() }
                : { type: 'reopen_task', task: task.id },
            )
          }}
        />
      )}
      <div className="body">
        <span className="name">
          <a draggable={false} href={addressOf({ screen: 'task', task: task.id })}><Drawn text={task.title} /></a>
        </span>
        <div className="meta">
          {isCard && when}
          {project !== undefined && isProjectShown && (
            <span className="proj">
              <i className="dot" style={withVariables({ '--d': dotColour(project.id) })} />
              <Drawn text={project.name} />
            </span>
          )}
          {task.repeat != null && <span>{describeRepeat(task.repeat.rule)}</span>}
          {people !== undefined && (
            <span className="people">
              <Faces people={task.assignees} state={state} />
              <span className="words">{people}</span>
            </span>
          )}
          {task.labels.map((label) => (
            <span key={label}><Drawn text={project?.board.labels[label] ?? ''} /></span>
          ))}
          {task.priority === 'high' && <span className="high"><Trans>Important</Trans></span>}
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
                <span className="name"><Drawn text={item.text} /></span>
              </li>
            ))}
          </ul>
        )}
      </div>
      {!isCard && when}
      {children}
    </li>
  )
}
