import { type Api, dataOf, RequestRefused } from '../api/client'
import type { ErrorCode, Language, MyChoices, Outcome, ProjectSync, Theme } from '../api/schema'
import type { Sent } from '../rules/rules'
import type { Device, Picture, RefusedChange, UnsentChange } from './device'

export interface PersonalChoice<Option> {
  unsent(): Option | undefined
  usual(): Option | undefined
  settle(sent: Option): void
  follow(option: Option | null): void
  forget(): void
}

export interface PersonalChoices {
  readonly theme: PersonalChoice<Theme>
  readonly language: PersonalChoice<Language>
}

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
    case 'turns_need_repeat':
    case 'cannot_take_turns':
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

type Answer = { readonly outcome: Outcome } | { readonly why: Final }

async function send(api: Api, { id, action }: UnsentChange): Promise<Answer> {
  try {
    return { outcome: await dataOf(api.POST('/v1/actions', { body: { id, action } })) }
  } catch (error) {
    const why = error instanceof RequestRefused ? finalAnswer(error.code) : undefined
    if (why === undefined) throw error
    return { why }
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

async function asUrl(picture: Blob): Promise<string> {
  const bytes = new Uint8Array(await picture.arrayBuffer())
  return `data:${picture.type};base64,${btoa(Array.from(bytes, (byte) => String.fromCharCode(byte)).join(''))}`
}

async function pictureIfItCanBeRead(api: Api, id: string): Promise<Picture | undefined> {
  try {
    const picture = await dataOf(api.GET('/v1/pictures/{picture}', { params: { path: { picture: id } }, parseAs: 'blob' }))
    return { id, url: await asUrl(picture) }
  } catch {
    return undefined
  }
}

function willNeverBeSaved(code: ErrorCode | undefined): boolean {
  return code === 'missing_scope' || finalAnswer(code) !== undefined
}

interface Chosen {
  readonly theme: Theme | null
  readonly language: Language | null
}

async function sendChoices(api: Api, choices: MyChoices, before: Chosen): Promise<Chosen> {
  try {
    return await dataOf(api.PATCH('/v1/me', { body: choices }))
  } catch (error) {
    if (error instanceof RequestRefused && willNeverBeSaved(error.code)) return before
    throw error
  }
}

async function agree(api: Api, { theme, language }: PersonalChoices, saved: Chosen, stopped: AbortSignal): Promise<void> {
  const pickedTheme = theme.unsent()
  const pickedLanguage = language.unsent() ?? (saved.language === null ? language.usual() : undefined)
  const choices = {
    ...(pickedTheme === undefined ? {} : { theme: pickedTheme }),
    ...(pickedLanguage === undefined ? {} : { language: pickedLanguage }),
  }
  const agreed = Object.keys(choices).length === 0 ? saved : await sendChoices(api, choices, saved)
  stopped.throwIfAborted()
  if (pickedTheme !== undefined) theme.settle(pickedTheme)
  if (pickedLanguage !== undefined) language.settle(pickedLanguage)
  theme.follow(agreed.theme)
  language.follow(agreed.language)
}

export async function exchange(
  api: Api,
  device: Device,
  choices: PersonalChoices,
  stopped: AbortSignal,
  onSomeoneElse: () => Promise<void>,
): Promise<void> {
  const { theme, language, ...me } = await dataOf(api.GET('/v1/me'))
  const { wasSomeoneElse } = await device.belongTo(me)
  if (wasSomeoneElse) {
    choices.theme.forget()
    choices.language.forget()
    await onSomeoneElse()
  }
  await agree(api, choices, { theme, language }, stopped)
  const { unsent, sequences, pictures } = await device.read()

  const refused = new Map<string, RefusedChange>()
  const sent: Sent[] = []
  for (const change of unsent) {
    if (change.by !== me.id) continue
    const { id, at, action } = change
    const answer = await send(api, change)
    if ('outcome' in answer) sent.push({ id, at, action, outcome: answer.outcome })
    else if (action.type !== 'undo' || !refused.has(action.action)) refused.set(id, { ...change, why: answer.why })
  }

  const projects = await dataOf(api.GET('/v1/projects'))
  const outdated = projects.filter(({ id, sequence }) => sequences.get(id) !== sequence)
  const synced = await Promise.all(outdated.map(({ id }) => changesIn(api, id, sequences.get(id))))
  const people = await dataOf(api.GET('/v1/people'))
  const known = new Set(pictures.map(({ id }) => id))
  const missing = people.flatMap(({ picture }) => (picture == null || known.has(picture) ? [] : [picture]))
  const newPictures = await Promise.all(missing.map((id) => pictureIfItCanBeRead(api, id)))

  await device.finish({
    settled: unsent.map(({ id }) => id),
    sent,
    refused: [...refused.values()],
    people,
    newPictures: newPictures.filter((picture) => picture !== undefined),
    projects: new Set(projects.map(({ id }) => id)),
    synced: synced.filter((sync) => sync !== undefined),
  })
}
