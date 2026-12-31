import ReactMarkdown from 'react-markdown'
import { drawn } from './Drawn'

const ALLOWED = [
  'p',
  'br',
  'strong',
  'em',
  'del',
  'code',
  'pre',
  'blockquote',
  'ul',
  'ol',
  'li',
  'hr',
  'a',
  'h1',
  'h2',
  'h3',
  'h4',
  'h5',
  'h6',
]

const SAFE_ADDRESS = /^(?:https?|mailto|tel):/i

export function Markdown({ text }: { readonly text: string }) {
  return (
    <div className="prose">
      <ReactMarkdown
        allowedElements={ALLOWED}
        unwrapDisallowed
        urlTransform={(url) => (SAFE_ADDRESS.test(url) ? url : undefined)}
        components={{
          a: ({ href, children }) =>
            href === undefined ? (
              <span>{drawn(children)}</span>
            ) : (
              <a href={href} target="_blank" rel="noopener noreferrer nofollow">
                {drawn(children)}
              </a>
            ),
          h1: ({ children }) => <h3>{drawn(children)}</h3>,
          h2: ({ children }) => <h4>{drawn(children)}</h4>,
          h3: ({ children }) => <h5>{drawn(children)}</h5>,
          h4: ({ children }) => <h6>{drawn(children)}</h6>,
          h5: ({ children }) => <h6>{drawn(children)}</h6>,
          h6: ({ children }) => <h6>{drawn(children)}</h6>,
          p: ({ children }) => <p>{drawn(children)}</p>,
          li: ({ children }) => <li>{drawn(children)}</li>,
          strong: ({ children }) => <strong>{drawn(children)}</strong>,
          em: ({ children }) => <em>{drawn(children)}</em>,
          del: ({ children }) => <del>{drawn(children)}</del>,
        }}
      >
        {text}
      </ReactMarkdown>
    </div>
  )
}
