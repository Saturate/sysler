const NOBODY_WE_KNOW = '?'
const NO_NAME = /^No name yet\b/

export function initialsOf(name: string | undefined): string {
  if (name === undefined || NO_NAME.test(name)) return NOBODY_WE_KNOW
  const words = (name.split('@')[0] ?? '').split(/[\s.\-_]+/)
  const letters = words.map((word) => /^\p{L}/u.exec(word)?.[0] ?? '').filter((letter) => letter !== '')
  const initials = letters.length > 1 ? [letters[0], letters.at(-1)] : letters
  return initials.length === 0 ? NOBODY_WE_KNOW : initials.join('').toLocaleUpperCase()
}
