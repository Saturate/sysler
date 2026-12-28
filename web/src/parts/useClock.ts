import { useEffect, useState } from 'react'

const LOOK_EVERY_MS = 20_000

export interface Clock {
  readonly day: string
  readonly time: string
}

function readClock(zone: string): string {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: zone, dateStyle: 'short', timeStyle: 'short' }).format(new Date())
}

export function useClock(zone: string): Clock {
  const [shown, setShown] = useState(() => readClock(zone))
  useEffect(() => {
    const look = () => {
      setShown(readClock(zone))
    }
    const every = setInterval(look, LOOK_EVERY_MS)
    document.addEventListener('visibilitychange', look)
    return () => {
      clearInterval(every)
      document.removeEventListener('visibilitychange', look)
    }
  }, [zone])
  const [day = '', time = ''] = shown.split(' ')
  return { day, time }
}
