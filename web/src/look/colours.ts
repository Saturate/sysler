const HUES = [28, 218, 158, 262, 338, 190, 52, 100]

function hueOf(id: string): number {
  let sum = 0
  for (const character of id) sum = (Math.imul(sum, 31) + character.charCodeAt(0)) >>> 0
  return HUES[sum % HUES.length] ?? 0
}

export function dotColour(project: string): string {
  return `hsl(${hueOf(project)} 60% 52%)`
}

interface Colours {
  readonly fill: string
  readonly edge: string
}

function coloursFrom(hue: number, mode: 'light' | 'dark'): Colours {
  return mode === 'light'
    ? { fill: `hsl(${hue} 65% 92%)`, edge: `hsl(${hue} 55% 55%)` }
    : { fill: `hsl(${hue} 40% 16%)`, edge: `hsl(${hue} 60% 55%)` }
}

export function calendarColours(calendar: string, mode: 'light' | 'dark'): Colours {
  return coloursFrom(hueOf(calendar), mode)
}

export function personColours(position: number, mode: 'light' | 'dark'): Colours {
  return coloursFrom(HUES[Math.max(position, 0) % HUES.length] ?? 0, mode)
}
