import { addressOf } from '../screens/route'
import type { Period } from './period'

interface Props {
  readonly screen: 'week' | 'month'
  readonly period: Period
  readonly today: string
  readonly day: string
}

export function Turner({ screen, period, today, day }: Props) {
  const isToday = day === today
  return (
    <nav className="turner" aria-label="Other days">
      <a className="button" href={addressOf({ screen, day: period.previous })} aria-label={`Previous ${screen}`}>
        <Arrow points="7,2 3,6 7,10" />
      </a>
      <a className="button" href={addressOf({ screen, day: undefined })} aria-current={isToday ? 'date' : undefined}>
        Today
      </a>
      <a className="button" href={addressOf({ screen, day: period.next })} aria-label={`Next ${screen}`}>
        <Arrow points="5,2 9,6 5,10" />
      </a>
      <span className="zoom">
        {(['week', 'month'] as const).map((one) => (
          <a
            key={one}
            href={addressOf({ screen: one, day: isToday ? undefined : day })}
            aria-current={one === screen ? 'page' : undefined}
          >
            {one === 'week' ? 'Week' : 'Month'}
          </a>
        ))}
      </span>
    </nav>
  )
}

function Arrow({ points }: { readonly points: string }) {
  return (
    <svg viewBox="0 0 12 12" aria-hidden="true">
      <polyline points={points} />
    </svg>
  )
}
