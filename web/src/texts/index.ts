import { useSyncExternalStore } from "react"

import * as de from "./de"
import * as en from "./en"
import { daysAgo, formats } from "./formats"

/** Every language has the same keys; the type of each German file sees to that. */
const LANGUAGES = { en, de } satisfies Record<string, typeof en>
export type Language = keyof typeof LANGUAGES
/** Each language in its own words. */
export const LANGUAGE_NAMES: Record<Language, string> = { en: "English", de: "Deutsch" }

const isLanguage = (code: string | null): code is Language => code !== null && code in LANGUAGES

/** The first language of the browser that the app speaks. */
export function preferred(languages: readonly string[]): Language {
  return languages.map((it) => it.slice(0, 2).toLowerCase()).find(isLanguage) ?? "en"
}

function make(language: Language) {
  const areas = LANGUAGES[language]
  const locale = navigator.languages.find((it) => it.toLowerCase().startsWith(language)) ?? language
  const say = formats(locale)
  /** "Today, 14:20", or the day for anything older than yesterday. */
  const when = (time: string) => {
    const date = new Date(time)
    const days = daysAgo(date)
    const { today, yesterday } = areas.common
    return days === 0 ? today(say.time(date)) : days === 1 ? yesterday(say.time(date)) : say.day(date)
  }
  return { language, ...areas, ...say, when }
}
export type Texts = ReturnType<typeof make>

const KEPT = "language"
const made: Partial<Record<Language, Texts>> = {}
const listeners = new Set<() => void>()
const kept = localStorage.getItem(KEPT)
let language = isLanguage(kept) ? kept : preferred(navigator.languages)
document.documentElement.lang = language

export function speak(chosen: Language) {
  language = chosen
  localStorage.setItem(KEPT, chosen)
  document.documentElement.lang = chosen
  for (const listener of listeners) listener()
}

const listen = (listener: () => void) => {
  listeners.add(listener)
  return () => void listeners.delete(listener)
}

/** All texts of the language that is chosen now, by area, and numbers and times in it. */
export const useTexts = (): Texts => useSyncExternalStore(listen, () => (made[language] ??= make(language)))
