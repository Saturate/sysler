// @vitest-environment happy-dom
import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, expect, it } from 'vitest'
import { Markdown } from './Markdown'

afterEach(cleanup)

it('shows HTML in a note as text', () => {
  const { container } = render(<Markdown text={'Hi <img src=x onerror=alert(1)>\n\n<script>alert(1)</script>'} />)
  expect(container.querySelector('img, script')).toBeNull()
  expect(container.textContent).toContain('<img src=x onerror=alert(1)>')
})

it('loads no pictures, so a note cannot tell anyone that it was read', () => {
  const { container } = render(<Markdown text="![cat](https://example.test/cat.png)" />)
  expect(container.querySelector('img')).toBeNull()
})

it.each(['javascript:alert(1)', 'JaVaScRiPt:alert(1)', 'data:text/html,x', 'java&#115;cript:alert(1)', '/v1/export', '//example.test'])(
  'does not make a link of %s',
  (address) => {
    render(<Markdown text={`[look](${address})`} />)
    expect(screen.getByText('look').closest('a')).toBeNull()
  },
)

it('opens a link without telling the other page where it came from', () => {
  render(<Markdown text="[shop](https://example.test/)" />)
  const link = screen.getByRole('link', { name: 'shop' })
  expect(link.getAttribute('rel')).toContain('noreferrer')
  expect(link.getAttribute('target')).toBe('_blank')
})

it('keeps the headings of a note below the headings of the page', () => {
  render(<Markdown text={'# Plan\n\n- one'} />)
  expect(screen.getByRole('heading', { level: 3 }).textContent).toBe('Plan')
  expect(screen.getByRole('listitem').textContent).toBe('one')
})
