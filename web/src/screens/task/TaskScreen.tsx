import { t } from '@lingui/core/macro'
import { Trans } from '@lingui/react/macro'
import { Ellipsis } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import type { Task } from '../../api/schema'
import type { HouseholdState } from '../../device/household'
import { AddLine } from '../../parts/AddLine'
import { Dragging, Handle, useMovable } from '../../parts/dragging'
import { EditableText } from '../../parts/EditableText'
import { Opener } from '../../parts/Opener'
import { mayEdit, type Save, type Submit } from '../../parts/TaskRow'
import { Tick } from '../../parts/Tick'
import { Page } from '../Page'
import { itemItFollows } from '../placing'
import { addressOf, go } from '../route'
import { Facts } from './Facts'
import { NotesField } from './NotesField'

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
      <div className="sheet">
        <div className="top">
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
            {!isReadOnly && (
              <Opener label={t`More`} name={t`More`} className="dots" face={<Ellipsis className="sign" />}>
                {() => (
                  <button
                    type="button"
                    className="wide"
                    onClick={() => {
                      submit({ type: 'delete_task', task: id })
                      go({ screen: 'today' })
                    }}
                  >
                    <Trans>Move to the trash</Trans>
                  </button>
                )}
              </Opener>
            )}
          </div>
          {isReadOnly && <p><Trans>You can look at this project, but not change it.</Trans></p>}
        </div>
        <Facts task={task} project={project} state={state} zone={zone} submit={submit} />
        <div className="writing">
          <NotesField task={task} isDisabled={isReadOnly} submit={submit} />
          <Checklist task={task} isDisabled={isReadOnly} submit={submit} save={save} />
        </div>
      </div>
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
  const [isStarted, setIsStarted] = useState(false)
  const ids = task.checklist.map(({ id }) => id)
  if (ids.length === 0 && !isStarted) {
    if (isDisabled) return null
    return (
      <button
        type="button"
        className="quiet"
        onClick={() => {
          setIsStarted(true)
        }}
      >
        <Trans>Add a checklist</Trans>
      </button>
    )
  }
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
          autoFocus={isStarted}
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
