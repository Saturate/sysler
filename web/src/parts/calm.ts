export function isCalm(): boolean {
  return matchMedia('(prefers-reduced-motion: reduce)').matches
}
