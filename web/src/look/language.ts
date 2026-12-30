import { i18n, type Messages } from '@lingui/core'
import { useSyncExternalStore } from 'react'
import type { Language } from '../api/schema'
import type { PersonalChoice } from '../device/exchange'

export const LANGUAGES = ['en', 'da'] as const satisfies readonly Language[]
export const LANGUAGE_NAMES: Record<Language, string> = { en: 'English', da: 'Dansk' }

const USUAL: Language = 'en'
const WRITTEN_AS: Record<Language, string> = { en: 'en-GB', da: 'da-DK' }
const WORDS: Record<Language, () => Promise<{ readonly messages: Messages }>> = {
  en: () => import('../words/en.po'),
  da: () => import('../words/da.po'),
}
const KEY = 'sysler-language'
const UNSENT = 'sysler-language-unsent'

function languageNamed(name: string | null | undefined): Language | undefined {
  return LANGUAGES.find((known) => known === name)
}

export function languageOf(wanted: readonly string[]): Language {
  const known = wanted.map((tag) => languageNamed(tag.split('-')[0]?.toLowerCase()))
  return known.find((language) => language !== undefined) ?? USUAL
}

function chosen(): Language {
  return languageNamed(localStorage.getItem(KEY)) ?? languageOf(navigator.languages)
}

export function shownLanguage(): Language {
  return languageNamed(i18n.locale) ?? USUAL
}

export function dateLocale(): string {
  return WRITTEN_AS[shownLanguage()]
}

export async function showLanguage(): Promise<void> {
  const language = chosen()
  const { messages } = await WORDS[language]()
  if (language !== chosen()) return
  document.documentElement.lang = language
  i18n.loadAndActivate({ locale: language, messages })
}

function change(language: Language): void {
  localStorage.setItem(KEY, language)
  if (language !== shownLanguage()) void showLanguage()
}

export function pickLanguage(language: Language): void {
  localStorage.setItem(UNSENT, language)
  change(language)
}

export function forgetLanguage(): void {
  localStorage.removeItem(KEY)
  localStorage.removeItem(UNSENT)
}

export const personalLanguage: PersonalChoice<Language> = {
  unsent: () => languageNamed(localStorage.getItem(UNSENT)),
  usual: chosen,
  settle(sent) {
    if (localStorage.getItem(UNSENT) === sent) localStorage.removeItem(UNSENT)
  },
  follow(language) {
    if (language !== null && localStorage.getItem(UNSENT) === null) change(language)
  },
  forget: forgetLanguage,
}

export function useLanguage(): Language {
  return useSyncExternalStore((listener) => i18n.on('change', listener), shownLanguage)
}
