import { type APIRequestContext, expect, type Page } from '@playwright/test'
import people from '../../rauthy/users.json' with { type: 'json' }
import type { Action } from '../src/api/schema'

function passwordOf(username: string): string {
  const person = people.find(({ preferred_username }) => preferred_username === username)
  if (person === undefined) throw new Error(`rauthy/users.json has no ${username}`)
  return person.password.Plain
}

export async function fillInSignIn(page: Page, username: string): Promise<void> {
  await page.getByLabel('E-Mail').fill(`${username}@example.test`)
  await page.getByRole('checkbox', { name: 'I consent to the' }).check({ force: true })
  await page.locator('form button[type=submit]').click()
  const password = page.locator('input[type=password]')
  await password.fill(passwordOf(username))
  await password.press('Enter')
}

export async function signIn(page: Page, username: string): Promise<void> {
  await page.goto('/')
  await page.getByRole('button', { name: /^(Sign in|Log ind)$/ }).click()
  await fillInSignIn(page, username)
  await expect(page.getByRole('region', { name: /^(Today|I dag)$/ })).toBeVisible()
}

export async function openSettings(page: Page): Promise<void> {
  await page.getByRole('link', { name: 'Settings' }).click()
  await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible()
}

export async function bearerOf(page: Page): Promise<string> {
  const asking = page.waitForRequest(/\/v1\/me$/)
  await page.reload()
  const header = (await asking).headers()['authorization']
  if (header === undefined) throw new Error('the app asked who it is without a token')
  return header
}

export async function submit(request: APIRequestContext, authorization: string, action: Action): Promise<void> {
  const reply = await request.post('/v1/actions', {
    headers: { authorization },
    data: { id: crypto.randomUUID(), action },
  })
  expect(reply.status(), await reply.text()).toBe(200)
}

export async function taskDueToday(request: APIRequestContext, authorization: string, title: string): Promise<string> {
  const [project, task] = [crypto.randomUUID(), crypto.randomUUID()]
  const zone = 'Europe/Copenhagen'
  const date = new Intl.DateTimeFormat('sv-SE', { timeZone: zone }).format(new Date())
  await submit(request, authorization, { type: 'create_project', project, name: 'Hjemmet' })
  await submit(request, authorization, { type: 'create_task', task, project, title })
  await submit(request, authorization, {
    type: 'set_due',
    task,
    applies_to: 'this_occurrence',
    due: { seen: null, to: { date, time: '08:00:00', zone } },
  })
  return task
}

export async function addTasksWhere(page: Page, request: APIRequestContext, authorization: string, task: string): Promise<void> {
  const answer = await request.get(`/v1/tasks/${task}`, { headers: { authorization } })
  const saved: unknown = await answer.json()
  if (typeof saved !== 'object' || saved === null || !('project' in saved)) throw new Error('a task is in a project')
  await page.evaluate((project) => {
    localStorage.setItem('sysler-last-project', project)
  }, String(saved.project))
}

export interface BoardOfThree {
  readonly project: string
  readonly name: string
  readonly task: (title: string) => string
}

export async function boardWith(
  request: APIRequestContext,
  authorization: string,
  titles: readonly string[],
): Promise<BoardOfThree> {
  const [project, todo, doing, done] = [
    crypto.randomUUID(),
    crypto.randomUUID(),
    crypto.randomUUID(),
    crypto.randomUUID(),
  ]
  const name = `Board ${project.slice(0, 8)}`
  await submit(request, authorization, { type: 'create_project', project, name })
  await submit(request, authorization, { type: 'add_column', project, column: todo, name: 'To do', rank: 'a' })
  await submit(request, authorization, { type: 'add_column', project, column: doing, name: 'Doing', rank: 'b' })
  await submit(request, authorization, { type: 'add_column', project, column: done, name: 'Done', rank: 'c' })
  await submit(request, authorization, { type: 'set_done_column', project, column: { seen: null, to: done } })
  const tasks = new Map<string, string>()
  for (const [index, title] of titles.entries()) {
    const task = crypto.randomUUID()
    tasks.set(title, task)
    await submit(request, authorization, { type: 'create_task', project, task, title })
    await submit(request, authorization, {
      type: 'move_card',
      task,
      placement: { seen: { column: todo, rank: '' }, to: { column: todo, rank: String.fromCharCode(97 + index * 3) } },
      moved_at: new Date().toISOString(),
    })
  }
  return {
    project,
    name,
    task: (title) => {
      const task = tasks.get(title)
      if (task === undefined) throw new Error(`there is no ${title}`)
      return task
    },
  }
}

export async function everythingKeptBy(page: Page): Promise<string> {
  return page.evaluate(async () => {
    const kept: unknown[] = [Object.entries(localStorage), Object.entries(sessionStorage), location.href, document.documentElement.outerHTML]
    for (const field of document.querySelectorAll('input')) kept.push(field.value)
    const whenDone = <Result>(request: IDBRequest<Result>) =>
      new Promise<Result>((resolve, reject) => {
        request.onsuccess = () => {
          resolve(request.result)
        }
        request.onerror = () => {
          reject(new Error('the database could not be read'))
        }
      })
    for (const { name } of await indexedDB.databases()) {
      if (name === undefined) continue
      const database = await whenDone(indexedDB.open(name))
      for (const store of database.objectStoreNames) {
        kept.push(await whenDone(database.transaction(store).objectStore(store).getAll()))
      }
      database.close()
    }
    for (const name of await caches.keys()) {
      for (const { url } of await (await caches.open(name)).keys()) kept.push(url)
    }
    return JSON.stringify(kept)
  })
}
