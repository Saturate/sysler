import { useEffect, useState } from 'react'

const LOOK_EVERY_MS = 20_000

function dayIn(zone: string): string {
  return new Intl.DateTimeFormat('sv-SE', { timeZone: zone, dateStyle: 'short' }).format(new Date())
}

export function useDay(zone: string): string {
  const [day, setDay] = useState(() => dayIn(zone))
  useEffect(() => {
    const look = () => {
      setDay(dayIn(zone))
    }
    const every = setInterval(look, LOOK_EVERY_MS)
    document.addEventListener('visibilitychange', look)
    return () => {
      clearInterval(every)
      document.removeEventListener('visibilitychange', look)
    }
  }, [zone])
  return day
}
