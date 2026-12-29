import type { HouseholdState } from '../device/household'
import { personColours } from '../look/colours'
import { useLook } from '../look/look'
import { initialsOf } from './initials'
import { withVariables } from './style'

export function Faces({ people, state }: { readonly people: readonly string[]; readonly state: HouseholdState }) {
  const { shown } = useLook()
  const everyone = [...state.people.keys()].sort()
  return (
    <span className="faces" aria-hidden="true">
      {people.map((id) => {
        const name = state.people.get(id) ?? (id === state.me?.id ? state.me.label : undefined)
        const picture = state.pictures.get(id)
        const { fill, edge } = personColours(everyone.indexOf(id), shown)
        return (
          <span key={id} className="face" title={name} style={withVariables({ '--c': fill, '--ce': edge })}>
            {picture === undefined ? initialsOf(name) : <img src={picture} alt="" />}
          </span>
        )
      })}
    </span>
  )
}
