import { withVariables } from './style'

const SEGMENTS = [0, 1, 2, 3, 4, 5, 6, 7]
const TURN = 360 / SEGMENTS.length

export function Slice() {
  return (
    <svg className="slice" viewBox="-50 -50 100 100" aria-hidden="true">
      <circle className="rind" r="49" />
      <circle className="pith" r="45.5" />
      {SEGMENTS.map((segment) => (
        <g key={segment} transform={`rotate(${(segment + 0.5) * TURN})`}>
          <g className="segment" style={withVariables({ '--i': segment })}>
            <path className="flesh" d="M0-8L-12.6-37.5Q0-43.5 12.6-37.5Z" />
            <path className="pulp" d="M-4.9 -21.4L-7.4 -32.2M-2.4 -16.8L-3.8 -26.7M-3.8 -30.8L-4.4 -35.7M-0.5 -14.0L-0.8 -23.0M-0.5 -28.0L-0.6 -37.0M1.3 -18.0L2.3 -32.9M3.5 -19.7L4.5 -25.6M6.2 -29.3L7.3 -34.2" />
          </g>
        </g>
      ))}
    </svg>
  )
}
