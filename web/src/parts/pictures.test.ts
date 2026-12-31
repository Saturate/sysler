import { Heart, Users } from 'lucide-react'
import { expect, it } from 'vitest'
import { piecesOf } from './pictures'

it('finds the emojis that have an icon and leaves the words alone', () => {
  expect(piecesOf('❤️ Os to')).toEqual([{ emoji: '❤️', icon: Heart }, ' Os to'])
  expect(piecesOf('❤ Os to')).toEqual([{ emoji: '❤', icon: Heart }, ' Os to'])
})

it('sees a family as one picture, whoever is in it', () => {
  for (const emoji of ['👨‍👩‍👦', '👩‍👩‍👧‍👦', '👨‍👧']) expect(piecesOf(emoji)).toEqual([{ emoji, icon: Users }])
})

it('keeps an emoji that has no icon, in one piece', () => {
  expect(piecesOf('❤‍🔥')).toEqual(['❤‍🔥'])
  expect(piecesOf('Fest 🦄 🏳️‍🌈 👩‍🚒 kl. 8 #1 ©')).toEqual(['Fest 🦄 🏳️‍🌈 👩‍🚒 kl. 8 #1 ©'])
})

it('never loses a character', () => {
  const text = '📅 7️⃣ dage 👍🏽 🇩🇰 💪🏽 og 🛒'
  expect(piecesOf(text).map((piece) => (typeof piece === 'string' ? piece : piece.emoji)).join('')).toBe(text)
})
