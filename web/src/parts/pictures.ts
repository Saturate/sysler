import {
  AlarmClock,
  Baby,
  Bath,
  Bed,
  Bell,
  Bike,
  BookOpen,
  BrushCleaning,
  Cake,
  CalendarDays,
  Camera,
  Car,
  Cat,
  CircleCheck,
  CircleQuestionMark,
  Clapperboard,
  Coffee,
  CreditCard,
  Dog,
  Dumbbell,
  Flame,
  Flower,
  Gamepad2,
  Gift,
  Heart,
  House,
  KeyRound,
  Lightbulb,
  type LucideIcon,
  Mail,
  MapPin,
  MessageCircle,
  Moon,
  Music,
  Package,
  PartyPopper,
  Pencil,
  Phone,
  PiggyBank,
  Pill,
  Pin,
  Pizza,
  Plane,
  Shirt,
  ShoppingCart,
  Snowflake,
  Sprout,
  Star,
  Stethoscope,
  Sun,
  Target,
  Trash2,
  TreeDeciduous,
  TreePine,
  TriangleAlert,
  Users,
  Utensils,
  Wine,
  Wrench,
} from 'lucide-react'

const PICTURES: readonly (readonly [emojis: string, icon: LucideIcon])[] = [
  ['❤ 🩷 🧡 💛 💚 💙 🩵 💜 🤎 🖤 🤍 💕 💖 💗', Heart],
  ['📅 📆 🗓', CalendarDays],
  ['✅ ☑ ✔', CircleCheck],
  ['💬 🗨 💭', MessageCircle],
  ['👪 👥 🧑‍🤝‍🧑', Users],
  ['👶 🍼', Baby],
  ['🏠 🏡', House],
  ['🛒 🛍', ShoppingCart],
  ['🎉 🥳 🎊', PartyPopper],
  ['🎂 🍰 🧁', Cake],
  ['🎁', Gift],
  ['🚗 🚙', Car],
  ['🚲 🚴', Bike],
  ['✈ 🛫', Plane],
  ['🧹 🧽 🧼', BrushCleaning],
  ['👕 👚 🧺', Shirt],
  ['🗑 🚮', Trash2],
  ['🌱 🪴 🌿', Sprout],
  ['🌸 🌷 🌻 🌹 🌺 🌼 💐', Flower],
  ['🌳', TreeDeciduous],
  ['🌲 🎄', TreePine],
  ['☀ 🌞', Sun],
  ['🌙 🌛', Moon],
  ['❄ ☃ ⛄', Snowflake],
  ['☕ 🫖', Coffee],
  ['🍽 🍴 🥘 🍲', Utensils],
  ['🍷', Wine],
  ['🍕', Pizza],
  ['🐶 🐕', Dog],
  ['🐱 🐈', Cat],
  ['💡', Lightbulb],
  ['🔧 🛠 🔨 🧰', Wrench],
  ['🔑 🗝', KeyRound],
  ['🔔', Bell],
  ['⏰', AlarmClock],
  ['📞 ☎ 📱', Phone],
  ['📧 ✉ 📩 📨', Mail],
  ['📦', Package],
  ['💰 💵 🐷', PiggyBank],
  ['💳', CreditCard],
  ['📚 📖 📕', BookOpen],
  ['🎵 🎶', Music],
  ['🎬 🍿', Clapperboard],
  ['🎮', Gamepad2],
  ['📷 📸', Camera],
  ['💊', Pill],
  ['🩺 🏥', Stethoscope],
  ['💪 🏋', Dumbbell],
  ['⭐ 🌟', Star],
  ['🔥', Flame],
  ['⚠', TriangleAlert],
  ['❓ ❔', CircleQuestionMark],
  ['📍', MapPin],
  ['📌', Pin],
  ['📝 ✏', Pencil],
  ['🎯', Target],
  ['🛏 😴', Bed],
  ['🛁 🚿', Bath],
]

const ICON_OF: ReadonlyMap<string, LucideIcon> = new Map(
  PICTURES.flatMap(([emojis, icon]) => emojis.split(' ').map((emoji) => [emoji, icon] as const)),
)

const EMOJI =
  /(\p{Extended_Pictographic}[\uFE0F\p{Emoji_Modifier}]*(?:\u200D\p{Extended_Pictographic}[\uFE0F\p{Emoji_Modifier}]*)*)/u
const HOW_IT_IS_COLOURED = /\uFE0F|\p{Emoji_Modifier}/gu
const FAMILY = /^[👨👩🧑](?:\u200D[👨👩🧑👦👧🧒])+$/u

function iconFor(emoji: string): LucideIcon | undefined {
  const plain = emoji.replaceAll(HOW_IT_IS_COLOURED, '')
  return ICON_OF.get(plain) ?? (FAMILY.test(plain) ? Users : undefined)
}

export type Piece = string | { readonly emoji: string; readonly icon: LucideIcon }

export function piecesOf(text: string): readonly Piece[] {
  const pieces: Piece[] = []
  for (const part of text.split(EMOJI)) {
    const icon = iconFor(part)
    const last = pieces.at(-1)
    if (icon !== undefined) pieces.push({ emoji: part, icon })
    else if (typeof last === 'string') pieces[pieces.length - 1] = last + part
    else if (part !== '') pieces.push(part)
  }
  return pieces
}

export function hasPicture(text: string): boolean {
  return piecesOf(text).some((piece) => typeof piece !== 'string')
}
