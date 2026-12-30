import { i18n, type MessageDescriptor } from '@lingui/core'
import { msg, t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import type { ReactNode } from 'react'
import type { Priority, Project, Task } from '../../api/schema'
import type { HouseholdState } from '../../device/household'
import { AddLine } from '../../parts/AddLine'
import { Dragging, Handle, useMovable } from '../../parts/dragging'
import { EditableText } from '../../parts/EditableText'
import { nameOf } from '../../parts/people'
import { mayEdit, type Save, type Submit } from '../../parts/TaskRow'
import { Tick } from '../../parts/Tick'
import { Page } from '../Page'
import { itemItFollows } from '../placing'
import { addressOf, go } from '../route'
import { NotesField } from './NotesField'
import { ReminderFields } from './ReminderFields'
import { TurnFields } from './TurnFields'
import { DueFields, RepeatFields } from './WhenFields'

const PRIORITIES = ['high', 'normal', 'low'] as const satisfies readonly Priority[]
const PRIORITY_NAMES: Record<Priority, MessageDescriptor> = { high: msg`High`, normal: msg`Normal`, low: msg`Low` }

interface Props {
  readonly id: string
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly save: Save
  readonly notices: ReactNode
}

export function TaskScreen({ id, state, zone, submit, save, notices }: Props) {
  const task = state.tasks.find((one) => one.id === id)
  const project = state.projects.find((one) => one.id === task?.project)
  const back = (
    <a className="back" href={addressOf({ screen: 'today' })}>
      <Trans>Back to Today</Trans>
    </a>
  )
  if (task === undefined || project === undefined) {
    const isDeleted = state.trash.some((one) => one.id === id)
    return (
      <Page name="single" title={t`Task`} notices={notices}>
        {back}
        <h1>{isDeleted ? t`This task is in the trash` : t`This task is not here`}</h1>
        {isDeleted ? (
          <button
            type="button"
            className="button main"
            onClick={() => {
              submit({ type: 'restore_task', task: id })
            }}
          >
            <Trans>Put it back</Trans>
          </button>
        ) : (
          <p><Trans>It was removed, or it is in a project you cannot see.</Trans></p>
        )}
      </Page>
    )
  }

  const isDone = task.status.state === 'done'
  const isReadOnly = !mayEdit(state, project.id)
  return (
    <Page name="single" title={task.title} notices={notices}>
      {back}
      <div className={isDone ? 'headline done' : 'headline'}>
        <Tick
          label={task.title}
          isDone={isDone}
          isDisabled={isReadOnly}
          onChange={(done) => {
            submit(
              done
                ? { type: 'complete_task', task: id, completed_at: new Date().toISOString() }
                : { type: 'reopen_task', task: id },
            )
          }}
        />
        <h1>
          <EditableText
            label={t`Title`}
            value={task.title}
            isDisabled={isReadOnly}
            onSave={(title) => {
              submit({ type: 'set_title', task: id, title })
            }}
          />
        </h1>
      </div>
      {isReadOnly && <p><Trans>You can look at this project, but not change it.</Trans></p>}
      <Checklist task={task} isDisabled={isReadOnly} submit={submit} save={save} />
      <NotesField task={task} isDisabled={isReadOnly} submit={submit} />
      <div className="fields">
        <DueFields task={task} zone={zone} isDisabled={isReadOnly} submit={submit} />
        <RepeatFields task={task} isDisabled={isReadOnly || isDone} submit={submit} />
        <TurnFields task={task} project={project} state={state} isDisabled={isReadOnly} submit={submit} />
        <ReminderFields task={task} project={project} isDisabled={isReadOnly} submit={submit} />
        <fieldset disabled={isReadOnly}>
          <legend><Trans>Priority</Trans></legend>
          <div className="choice">
            {PRIORITIES.map((priority) => (
              <label key={priority}>
                <input
                  type="radio"
                  name="priority"
                  checked={task.priority === priority}
                  onChange={() => {
                    submit({ type: 'set_priority', task: id, priority: { seen: task.priority, to: priority } })
                  }}
                />
                {i18n._(PRIORITY_NAMES[priority])}
              </label>
            ))}
          </div>
        </fieldset>
        <People task={task} project={project} state={state} isDisabled={isReadOnly} submit={submit} />
        <Labels task={task} project={project} isDisabled={isReadOnly} submit={submit} />
        <fieldset disabled={isReadOnly}>
          <legend><Trans>Project</Trans></legend>
          <select
            aria-label={t`Project`}
            value={project.id}
            onChange={({ target }) => {
              submit({ type: 'move_task', task: id, project: { seen: project.id, to: target.value } })
            }}
          >
            {state.projects
              .filter((one) => one.id === project.id || (!one.archived && mayEdit(state, one.id)))
              .map((one) => (
                <option key={one.id} value={one.id}>
                  {one.name}
                </option>
              ))}
          </select>
        </fieldset>
      </div>
      {!isReadOnly && (
        <button
          type="button"
          className="button apart"
          onClick={() => {
            submit({ type: 'delete_task', task: id })
            go({ screen: 'today' })
          }}
        >
          <Trans>Move to the trash</Trans>
        </button>
      )}
    </Page>
  )
}

interface PartProps {
  readonly task: Task
  readonly isDisabled: boolean
  readonly submit: Submit
}

const CHECKLIST = 'checklist'

function Checklist({ task, isDisabled, submit, save }: PartProps & { readonly save: Save }) {
  const ids = task.checklist.map(({ id }) => id)
  if (isDisabled && ids.length === 0) return null
  return (
    <section aria-label={t`Checklist`}>
      <h2 className="apart"><Trans>Checklist</Trans></h2>
      <Dragging
        order={[{ place: CHECKLIST, items: ids }]}
        onDrop={async (item, { before = item }) => {
          await save({ type: 'move_checklist_item', task: task.id, item, after: itemItFollows(ids, item, before) })
        }}
      >
        <ul className="steps">
          {task.checklist.map((step, index) =>
            isDisabled || ids.length === 1 ? (
              <li key={step.id} className={step.done ? 'done' : ''} data-slides={step.id}>
                <Step task={task} step={step} isDisabled={isDisabled} submit={submit} />
              </li>
            ) : (
              <MovableStep key={step.id} task={task} step={step} index={index} submit={submit} />
            ),
          )}
        </ul>
      </Dragging>
      {!isDisabled && (
        <AddLine
          label={t`Add to the checklist`}
          onAdd={(text) => {
            submit({ type: 'add_checklist_item', task: task.id, item: crypto.randomUUID(), text })
          }}
        />
      )}
    </section>
  )
}

interface StepProps extends PartProps {
  readonly step: Task['checklist'][number]
}

function MovableStep({ index, ...props }: Omit<StepProps, 'isDisabled'> & { readonly index: number }) {
  const { id, text, done } = props.step
  const { ref, handleRef, className, style } = useMovable({ kind: 'step', id, name: text, place: CHECKLIST, index })
  return (
    <li ref={ref} className={`${className} ${done ? 'done' : ''}`} style={style} data-slides={id} data-lands>
      <Handle handleRef={handleRef} label={t`Drag ${text}`} className="grabber" />
      <Step {...props} isDisabled={false} />
    </li>
  )
}

function Step({ task, step: { id, text, done }, isDisabled, submit }: StepProps) {
  return (
    <>
      <Tick
        label={text}
        isDone={done}
        isDisabled={isDisabled}
        onChange={(isDone) => {
          submit({ type: 'set_checklist_item_done', task: task.id, item: id, done: isDone })
        }}
      />
      <EditableText
        label={t`Change “${text}”`}
        value={text}
        isDisabled={isDisabled}
        onSave={(edit) => {
          submit({ type: 'rename_checklist_item', task: task.id, item: id, text: edit })
        }}
      />
      {!isDisabled && (
        <button
          type="button"
          className="remove"
          aria-label={t`Remove “${text}”`}
          onClick={() => {
            submit({ type: 'remove_checklist_item', task: task.id, item: id })
          }}
        >
          <Trans>Remove</Trans>
        </button>
      )}
    </>
  )
}

interface PeopleProps extends PartProps {
  readonly project: Project
  readonly state: HouseholdState
}

function People({ task, project, state, isDisabled, submit }: PeopleProps) {
  const people = [...new Set([...Object.keys(project.members), ...task.assignees])]
  return (
    <fieldset disabled={isDisabled}>
      <legend><Trans>Who does it</Trans></legend>
      <div className="choice">
        {people.map((user) => (
          <label key={user}>
            <input
              type="checkbox"
              checked={task.assignees.includes(user)}
              onChange={({ target }) => {
                submit({ type: 'set_assignee', task: task.id, user, assigned: target.checked })
              }}
            />
            {nameOf(user, state)}
          </label>
        ))}
      </div>
    </fieldset>
  )
}

function Labels({ task, project, isDisabled, submit }: PartProps & { readonly project: Project }) {
  const labels = Object.entries(project.board.labels).sort(([, one], [, other]) => one.localeCompare(other))
  return (
    <fieldset disabled={isDisabled}>
      <legend><Trans>Labels</Trans></legend>
      <div className="choice">
        {labels.map(([label, name]) => (
          <label key={label}>
            <input
              type="checkbox"
              checked={task.labels.includes(label)}
              onChange={({ target }) => {
                submit({ type: 'set_label', task: task.id, label, on: target.checked })
              }}
            />
            {name}
          </label>
        ))}
      </div>
      {!isDisabled && (
        <AddLine
          label={t`New label`}
          onAdd={(name) => {
            const label = crypto.randomUUID()
            submit(
              { type: 'add_label', project: project.id, label, name },
              { type: 'set_label', task: task.id, label, on: true },
            )
          }}
        />
      )}
    </fieldset>
  )
}
