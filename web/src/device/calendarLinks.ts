import { t } from '@lingui/core/macro'
import { type Api, dataOf, RequestRefused } from '../api/client'
import type { CalendarChange, CalendarView, NewCalendar } from '../api/schema'

export class CalendarLinks {
  readonly #api: Api
  readonly #onChange: () => Promise<void>

  constructor(api: Api, onChange: () => Promise<void>) {
    this.#api = api
    this.#onChange = onChange
  }

  all(): Promise<CalendarView[]> {
    return dataOf(this.#api.GET('/v1/calendars'))
  }

  async add(calendar: NewCalendar): Promise<void> {
    await dataOf(this.#api.POST('/v1/calendars', { body: calendar }))
    await this.#onChange()
  }

  async change(calendar: string, change: CalendarChange): Promise<void> {
    await dataOf(this.#api.PATCH('/v1/calendars/{calendar}', { params: { path: { calendar } }, body: change }))
    await this.#onChange()
  }

  async remove(calendar: string): Promise<void> {
    const { error, response } = await this.#api.DELETE('/v1/calendars/{calendar}', { params: { path: { calendar } } })
    if (!response.ok) throw new RequestRefused(error?.error, error?.message ?? t`the server did not answer`)
    await this.#onChange()
  }
}
