import { t } from '@lingui/core/macro'
import { type Api, dataOf, RequestRefused } from '../api/client'
import type { AppPasswordView, AppProject, AppSettings, MadeAppPassword, NewAppPassword } from '../api/schema'

export class AppPasswords {
  readonly #api: Api

  constructor(api: Api) {
    this.#api = api
  }

  all(): Promise<AppPasswordView[]> {
    return dataOf(this.#api.GET('/v1/app-passwords'))
  }

  make(app: NewAppPassword): Promise<MadeAppPassword> {
    return dataOf(this.#api.POST('/v1/app-passwords', { body: app }))
  }

  projects(): Promise<AppProject[]> {
    return dataOf(this.#api.GET('/v1/app-projects'))
  }

  showProject(project: string, isShown: boolean): Promise<AppProject> {
    return dataOf(
      this.#api.PUT('/v1/app-projects/{project}', { params: { path: { project } }, body: { is_shown: isShown } }),
    )
  }

  settings(): Promise<AppSettings> {
    return dataOf(this.#api.GET('/v1/app-settings'))
  }

  showOverdueToday(isShown: boolean): Promise<AppSettings> {
    return dataOf(this.#api.PUT('/v1/app-settings', { body: { overdue_is_shown_today: isShown } }))
  }

  async remove(app: string): Promise<void> {
    const { error, response } = await this.#api.DELETE('/v1/app-passwords/{app}', { params: { path: { app } } })
    if (!response.ok) throw new RequestRefused(error?.error, error?.message ?? t`the server did not answer`)
  }
}
