import { type ReactNode, useState } from 'react'
import type { Project, RemindWhenUnassigned, Role } from '../api/schema'
import type { HouseholdState } from '../device/household'
import { AddLine } from '../parts/AddLine'
import { Confirm } from '../parts/Confirm'
import { EditableText } from '../parts/EditableText'
import type { Submit } from '../parts/TaskRow'
import { useDraft } from '../parts/useDraft'
import { rankBetween } from '../rules/rules'
import { Page } from './Page'
import { inRankOrder, ranksBetween } from './placing'
import { addressOf, go } from './route'

const ROLES: Record<Role, string> = {
  viewer: 'Can look',
  editor: 'Can change tasks',
  owner: 'Can change everything',
}
const WHO: Record<RemindWhenUnassigned, string> = {
  everyone: 'Everyone in the project',
  whoever_set_it: 'Whoever set the reminder',
  nobody: 'Nobody',
}

interface Props {
  readonly id: string
  readonly state: HouseholdState
  readonly submit: Submit
  readonly notices: ReactNode
}

interface PartProps {
  readonly project: Project
  readonly submit: Submit
  readonly isDisabled: boolean
}

function keysOf<Key extends string>(names: Record<Key, string>): Key[] {
  const keys: Key[] = []
  for (const key in names) keys.push(key)
  return keys
}

export function ProjectScreen({ id, state, submit, notices }: Props) {
  const project = state.projects.find((one) => one.id === id)
  if (project === undefined || state.me === undefined) {
    return (
      <Page name="settings" title="Project" notices={notices}>
        <h1>This project is not here</h1>
        <p>It was removed, or it is not shared with you.</p>
      </Page>
    )
  }
  const me = state.me.id
  const role = project.members[me]
  const isOwner = role === 'owner'
  const mayChangeBoard = isOwner || role === 'editor'
  return (
    <Page name="settings" title={`${project.name}, settings`} notices={notices}>
      <h1>
        <EditableText
          label="Name of the project"
          value={project.name}
          isDisabled={!isOwner}
          onSave={(name) => {
            submit({ type: 'rename_project', project: id, name })
          }}
        />
      </h1>
      {project.archived ? (
        <p>This project is archived. Its tasks are kept.</p>
      ) : (
        <p>
          <a href={addressOf({ screen: 'board', project: id })}>Open the board</a>
        </p>
      )}
      {!isOwner && (
        <p>{mayChangeBoard ? 'Only an owner can change the name, people and reminders.' : 'You can look at this project, but not change it.'}</p>
      )}
      <Columns project={project} submit={submit} isDisabled={!mayChangeBoard} />
      <Labels project={project} submit={submit} isDisabled={!mayChangeBoard} />
      <People project={project} state={state} me={me} submit={submit} isDisabled={!isOwner} />
      <Reminders project={project} submit={submit} isDisabled={!isOwner} />
      {isOwner && (
        <button
          type="button"
          className="button apart"
          onClick={() => {
            submit({ type: 'archive_project', project: id, archived: !project.archived })
          }}
        >
          {project.archived ? 'Bring it back' : 'Archive this project'}
        </button>
      )}
    </Page>
  )
}

function Columns({ project, submit, isDisabled }: PartProps) {
  const { columns, done_column } = project.board
  const ordered = inRankOrder(columns)

  function move(from: number, to: number) {
    const order = ordered.toSpliced(from, 1)
    const moved = ordered[from]
    const ranks = ranksBetween(ordered.length)
    if (moved === undefined || ranks === undefined) return
    const after = order.toSpliced(to, 0, moved)
    submit(
      ...after.flatMap(([column, { rank }], index) => {
        const next = ranks[index] ?? rank
        return next === rank
          ? []
          : [{ type: 'move_column', project: project.id, column, rank: { seen: rank, to: next } } as const]
      }),
    )
  }

  return (
    <section aria-label="Columns">
      <h2 className="apart">Columns</h2>
      <ul className="rows">
        {ordered.map(([column, { name }], index) => (
          <li key={column}>
            <EditableText
              label={`Name of the column ${name}`}
              value={name}
              isDisabled={isDisabled}
              onSave={(edit) => {
                submit({ type: 'rename_column', project: project.id, column, name: edit })
              }}
            />
            {!isDisabled && (
              <>
                <button
                  type="button"
                  className="button"
                  aria-label={`Move ${name} earlier`}
                  disabled={index === 0}
                  onClick={() => {
                    move(index, index - 1)
                  }}
                >
                  Earlier
                </button>
                <button
                  type="button"
                  className="button"
                  aria-label={`Move ${name} later`}
                  disabled={index === ordered.length - 1}
                  onClick={() => {
                    move(index, index + 1)
                  }}
                >
                  Later
                </button>
                <Confirm
                  label="Remove"
                  name={`Remove the column ${name}`}
                  question={`Remove ${name}? Its tasks are kept, outside any column.`}
                  onConfirm={() => {
                    submit({ type: 'remove_column', project: project.id, column })
                  }}
                />
              </>
            )}
          </li>
        ))}
      </ul>
      {!isDisabled && (
        <AddLine
          label="New column"
          onAdd={(name) => {
            const rank = rankBetween(ordered.at(-1)?.[1].rank, undefined) ?? ''
            submit({ type: 'add_column', project: project.id, column: crypto.randomUUID(), name, rank })
          }}
        />
      )}
      <label className="setting">
        A task is done when it is in
        <select
          value={done_column ?? ''}
          disabled={isDisabled}
          onChange={({ target }) => {
            const to = target.value === '' ? null : target.value
            submit({ type: 'set_done_column', project: project.id, column: { seen: done_column ?? null, to } })
          }}
        >
          <option value="">No column does that</option>
          {ordered.map(([column, { name }]) => (
            <option key={column} value={column}>
              {name}
            </option>
          ))}
        </select>
      </label>
    </section>
  )
}

function Labels({ project, submit, isDisabled }: PartProps) {
  const labels = Object.entries(project.board.labels).sort(([, one], [, other]) => one.localeCompare(other))
  return (
    <section aria-label="Labels">
      <h2 className="apart">Labels</h2>
      {isDisabled && labels.length === 0 && <p>There are no labels.</p>}
      <ul className="rows">
        {labels.map(([label, name]) => (
          <li key={label}>
            <EditableText
              label={`Name of the label ${name}`}
              value={name}
              isDisabled={isDisabled}
              onSave={(edit) => {
                submit({ type: 'rename_label', project: project.id, label, name: edit })
              }}
            />
            {!isDisabled && (
              <Confirm
                label="Remove"
                name={`Remove the label ${name}`}
                question={`Remove ${name} from every task?`}
                onConfirm={() => {
                  submit({ type: 'remove_label', project: project.id, label })
                }}
              />
            )}
          </li>
        ))}
      </ul>
      {!isDisabled && (
        <AddLine
          label="New label"
          onAdd={(name) => {
            submit({ type: 'add_label', project: project.id, label: crypto.randomUUID(), name })
          }}
        />
      )}
    </section>
  )
}

interface PeopleProps extends PartProps {
  readonly state: HouseholdState
  readonly me: string
}

function People({ project, state, me, submit, isDisabled }: PeopleProps) {
  const [chosen, setChosen] = useState('')
  const [role, setRole] = useState<Role>('editor')
  const nameOf = (user: string) => (user === me ? 'You' : (state.people.get(user) ?? 'Someone'))
  const members = Object.entries(project.members)
  const others = [...state.people].filter(([user]) => project.members[user] === undefined)
  const owners = members.filter(([, held]) => held === 'owner').length

  return (
    <section aria-label="People">
      <h2 className="apart">People</h2>
      <ul className="rows">
        {members.map(([user, held]) => {
          const isLastOwner = held === 'owner' && owners === 1
          return (
            <li key={user}>
              <span className="grow">{nameOf(user)}</span>
              <RoleChoice
                label={`What ${user === me ? 'you' : nameOf(user)} can do`}
                value={held}
                isDisabled={isDisabled || isLastOwner}
                onChoose={(next) => {
                  submit({ type: 'set_member', project: project.id, user, role: next })
                }}
              />
              {user === me && !isLastOwner && (
                <Confirm
                  label="Leave"
                  question="Leave this project? An owner has to add you again."
                  onConfirm={() => {
                    submit({ type: 'remove_member', project: project.id, user })
                    go({ screen: 'board', project: undefined })
                  }}
                />
              )}
              {user !== me && !isDisabled && (
                <Confirm
                  label="Remove"
                  name={`Remove ${nameOf(user)}`}
                  question={`Remove ${nameOf(user)} from this project?`}
                  onConfirm={() => {
                    submit({ type: 'remove_member', project: project.id, user })
                  }}
                />
              )}
            </li>
          )
        })}
      </ul>
      {!isDisabled && others.length === 0 && <p>Somebody new has to sign in to Sysler once. Then you can add them here.</p>}
      {!isDisabled && others.length > 0 && (
        <form
          className="line"
          onSubmit={(event) => {
            event.preventDefault()
            if (chosen === '') return
            submit({ type: 'set_member', project: project.id, user: chosen, role })
            setChosen('')
          }}
        >
          <select
            aria-label="Add somebody"
            value={chosen}
            onChange={({ target }) => {
              setChosen(target.value)
            }}
          >
            <option value="">Add somebody</option>
            {others.map(([user, label]) => (
              <option key={user} value={user}>
                {label}
              </option>
            ))}
          </select>
          <RoleChoice label="What they can do" value={role} isDisabled={false} onChoose={setRole} />
          <button type="submit" className="button" disabled={chosen === ''}>
            Add
          </button>
        </form>
      )}
    </section>
  )
}

interface RoleProps {
  readonly label: string
  readonly value: Role
  readonly isDisabled: boolean
  readonly onChoose: (role: Role) => void
}

function RoleChoice({ label, value, isDisabled, onChoose }: RoleProps) {
  const roles = keysOf(ROLES)
  return (
    <select
      aria-label={label}
      value={value}
      disabled={isDisabled}
      onChange={({ target }) => {
        const role = roles.find((one) => one === target.value)
        if (role !== undefined) onChoose(role)
      }}
    >
      {roles.map((role) => (
        <option key={role} value={role}>
          {ROLES[role]}
        </option>
      ))}
    </select>
  )
}

function Reminders({ project, submit, isDisabled }: PartProps) {
  const { when_unassigned, whole_day_tasks_at } = project.reminders
  const time = whole_day_tasks_at.slice(0, 5)
  const { draft, change, finish } = useDraft<string>((to) => {
    if (to === '' || to === time) return
    submit({
      type: 'set_whole_day_reminder_time',
      project: project.id,
      time: { seen: whole_day_tasks_at, to: `${to}:00` },
    })
  })
  const choices = keysOf(WHO)
  return (
    <section aria-label="Reminders">
      <h2 className="apart">Reminders</h2>
      <label className="setting">
        When nobody is chosen for a task, remind
        <select
          value={when_unassigned}
          disabled={isDisabled}
          onChange={({ target }) => {
            const to = choices.find((one) => one === target.value)
            if (to === undefined) return
            submit({ type: 'set_unassigned_reminders', project: project.id, remind: { seen: when_unassigned, to } })
          }}
        >
          {choices.map((choice) => (
            <option key={choice} value={choice}>
              {WHO[choice]}
            </option>
          ))}
        </select>
      </label>
      <label className="setting">
        A task without a time counts as due at
        <input
          type="time"
          value={draft ?? time}
          disabled={isDisabled}
          onChange={({ target }) => {
            change(target.value)
          }}
          onBlur={finish}
        />
      </label>
    </section>
  )
}
