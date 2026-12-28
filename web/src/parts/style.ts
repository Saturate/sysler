import type { CSSProperties } from 'react'

export type Variables = Readonly<Record<`--${string}`, string | number>>

export function withVariables(variables: Variables): CSSProperties {
  return variables
}
