import { type ReactNode, type SubmitEvent, useState } from 'react'
import type { Priority, Project, Task } from '../../api/schema'
import type { HouseholdState } from '../../device/household'
import { capitalised } from '../../parts/describe'
import { EditableText } from '../../parts/EditableText'
import { mayEdit, type Submit } from '../../parts/TaskRow'
import { Tick } from '../../parts/Tick'
import { Page } from '../Page'
import { addressOf, go } from '../route'
import { NotesField } from './NotesField'
import { ReminderFields } from './ReminderFields'
import { DueFields, RepeatFields } from './WhenFields'

const PRIORITIES = ['high', 'normal', 'low'] as const satisfies readonly Priority[]
const MAX_CHARS = 500

interface Props {
  readonly id: string
  readonly state: HouseholdState
  readonly zone: string
  readonly submit: Submit
  readonly notices: ReactNode
}

export function TaskScreen({ id, state, zone, submit, notices }: Props) {
  const task = state.tasks.find((one) => one.id === id)
  const project = state.projects.find((one) => one.id === task?.project)
  const back = (
    <a className="back" href={addressOf({ screen: 'today' })}>
      Back to Today
    </a>
  )
  if (task === undefined || project === undefined) {
    const isDeleted = state.trash.some((one) => one.id === id)
    return (
      <Page name="single" title="Task" notices={notices}>
        {back}
        <h1>{isDeleted ? 'This task is in the trash' : 'This task is not here'}</h1>
        {isDeleted ? (
          <button
            type="button"
            className="button main"
            onClick={() => {
              submit({ type: 'restore_task', task: id })
            }}
          >
            Put it back
          </button>
        ) : (
          <p>It was removed, or it is in a project you cannot see.</p>
        )}
      </Page>
    )
  }

  const isDone = task.status.state === 'done'
  const isReadOnly = !mayEdit(state, project.id)
  const isDisabled = isReadOnly || isDone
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
            label="Title"
            value={task.title}
            isDisabled={isDisabled}
            onSave={(title) => {
              submit({ type: 'set_title', task: id, title })
            }}
          />
        </h1>
      </div>
      {isReadOnly && <p>You can look at this project, but not change it.</p>}
      {isDone && !isReadOnly && <p>This task is done. Untick it to change it.</p>}
      <Checklist task={task} isDisabled={isDisabled} submit={submit} />
      <NotesField task={task} isDisabled={isDisabled} submit={submit} />
      <div className="fields">
        <DueFields task={task} zone={zone} isDisabled={isDisabled} submit={submit} />
        <RepeatFields task={task} isDisabled={isDisabled} submit={submit} />
        <ReminderFields task={task} project={project} isDisabled={isDisabled} submit={submit} />
        <fieldset disabled={isDisabled}>
          <legend>Priority</legend>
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
                {capitalised(priority)}
              </label>
            ))}
          </div>
        </fieldset>
        <People task={task} project={project} state={state} isDisabled={isDisabled} submit={submit} />
        <Labels task={task} project={project} isDisabled={isDisabled} submit={submit} />
        <fieldset disabled={isDisabled}>
          <legend>Project</legend>
          <select
            aria-label="Project"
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
          Move to the trash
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

function Checklist({ task, isDisabled, submit }: PartProps) {
  if (isDisabled && task.checklist.length === 0) return null
  return (
    <section aria-label="Checklist">
      <h2 className="apart">Checklist</h2>
      <ul className="steps">
        {task.checklist.map(({ id, text, done }) => (
          <li key={id} className={done ? 'done' : ''}>
            <Tick
              label={text}
              isDone={done}
              isDisabled={isDisabled}
              onChange={(isDone) => {
                submit({ type: 'set_checklist_item_done', task: task.id, item: id, done: isDone })
              }}
            />
            <EditableText
              label={`Change “${text}”`}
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
                aria-label={`Remove “${text}”`}
                onClick={() => {
                  submit({ type: 'remove_checklist_item', task: task.id, item: id })
                }}
              >
                Remove
              </button>
            )}
          </li>
        ))}
      </ul>
      {!isDisabled && (
        <AddLine
          label="Add to the checklist"
          onAdd={(text) => {
            submit({ type: 'add_checklist_item', task: task.id, item: crypto.randomUUID(), text })
          }}
        />
      )}
    </section>
  )
}

function AddLine({ label, onAdd }: { readonly label: string; readonly onAdd: (text: string) => void }) {
  const [text, setText] = useState('')
  function add(event: SubmitEvent) {
    event.preventDefault()
    if (text.trim() === '') return
    onAdd(text.trim())
    setText('')
  }
  return (
    <form className="line" onSubmit={add}>
      <input
        className="add"
        aria-label={label}
        placeholder={label}
        maxLength={MAX_CHARS}
        autoComplete="off"
        value={text}
        onChange={({ target }) => {
          setText(target.value)
        }}
      />
      {text.trim() !== '' && (
        <button type="submit" className="button">
          Add
        </button>
      )}
    </form>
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
      <legend>Who does it</legend>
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
            {user === state.me?.id ? 'You' : (state.people.get(user) ?? 'Someone')}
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
      <legend>Labels</legend>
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
          label="New label"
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
