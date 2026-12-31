import { Children, type ReactNode } from 'react'
import { usePictures } from '../look/look'
import { piecesOf } from './pictures'

export function Drawn({ text }: { readonly text: string }) {
  const pictures = usePictures()
  if (pictures === 'emojis') return text
  return piecesOf(text).map((piece, position) => {
    if (typeof piece === 'string') return piece
    const { emoji, icon: Icon } = piece
    return (
      <span key={position} className="drawn">
        <Icon />
        <span>{emoji}</span>
      </span>
    )
  })
}

export function drawn(children: ReactNode): ReactNode {
  return Children.map(children, (child) => (typeof child === 'string' ? <Drawn text={child} /> : child))
}
