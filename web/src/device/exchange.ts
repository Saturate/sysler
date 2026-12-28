import { type Api, dataOf, RequestRefused } from '../api/client'
import type { ErrorCode, ProjectSync } from '../api/schema'
import type { Device, RefusedChange, UnsentChange } from './device'

type Final = RefusedChange['why']

function finalAnswer(code: ErrorCode | undefined): Final | undefined {
  switch (code) {
    case undefined:
    case 'unauthorized':
    case 'missing_scope':
    case 'sign_in_unavailable':
    case 'busy':
    case 'internal':
      return undefined
    case 'invalid_request':
    case 'not_found':
    case 'not_allowed':
    case 'last_owner':
    case 'id_taken':
    case 'action_id_reused':
    case 'repeat_needs_due_date':
    case 'reminder_needs_due_date':
    case 'task_is_done':
    case 'task_in_trash':
    case 'outside_calendar':
    case 'nothing_to_undo':
    case 'changed_since':
    case 'unknown_person':
    case 'not_a_member':
      return code
  }
}

async function send(api: Api, { id, action }: UnsentChange): Promise<Final | undefined> {
  try {
    await dataOf(api.POST('/v1/actions', { body: { id, action } }))
    return undefined
  } catch (error) {
    const why = error instanceof RequestRefused ? finalAnswer(error.code) : undefined
    if (why === undefined) throw error
    return why
  }
}

async function changesIn(api: Api, project: string, after: number | undefined): Promise<ProjectSync | undefined> {
  try {
    const query = after === undefined ? {} : { after }
    return await dataOf(api.GET('/v1/projects/{project}/sync', { params: { path: { project }, query } }))
  } catch (error) {
    if (error instanceof RequestRefused && error.code === 'not_found') return undefined
    throw error
  }
}

export async function exchange(api: Api, device: Device, onSomeoneElse: () => Promise<void>): Promise<void> {
  const me = await dataOf(api.GET('/v1/me'))
  const { wasSomeoneElse } = await device.belongTo(me)
  if (wasSomeoneElse) await onSomeoneElse()
  const { unsent, sequences } = await device.read()

  const refused: RefusedChange[] = []
  for (const change of unsent) {
    if (change.by !== me.id) continue
    const why = await send(api, change)
    if (why !== undefined) refused.push({ ...change, why })
  }

  const projects = await dataOf(api.GET('/v1/projects'))
  const outdated = projects.filter(({ id, sequence }) => sequences.get(id) !== sequence)
  const synced = await Promise.all(outdated.map(({ id }) => changesIn(api, id, sequences.get(id))))
  const people = await dataOf(api.GET('/v1/people'))

  await device.finish({
    settled: unsent.map(({ id }) => id),
    refused,
    people,
    projects: new Set(projects.map(({ id }) => id)),
    synced: synced.filter((sync) => sync !== undefined),
  })
}
