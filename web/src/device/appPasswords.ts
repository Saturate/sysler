import { t } from '@lingui/core/macro'
import { type Api, dataOf, RequestRefused } from '../api/client'
import type { AppPasswordView, MadeAppPassword, NewAppPassword } from '../api/schema'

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

  async remove(app: string): Promise<void> {
    const { error, response } = await this.#api.DELETE('/v1/app-passwords/{app}', { params: { path: { app } } })
    if (!response.ok) throw new RequestRefused(error?.error, error?.message ?? t`the server did not answer`)
  }
}
