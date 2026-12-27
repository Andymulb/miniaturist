import { expect, test } from "vitest"

import * as de from "./de"
import * as en from "./en"

/** Every folder is a language, so a new one is tested by itself. */
const languages = Object.entries(import.meta.glob<typeof en>("./*/index.ts", { eager: true })).map(
  ([path, texts]) => [path.split("/")[1], texts] as const,
)

/** Every text with its key. Functions get values, so that their words count too. */
function* texts(part: unknown, key: string): Generator<[string, string]> {
  if (typeof part === "string") yield [key, part]
  else if (typeof part === "function") for (const one of [1, 2]) yield [key, String(part(one, one))]
  else for (const [name, inner] of Object.entries(part as object)) yield* texts(inner, `${key}.${name}`)
}

// See README.md: the typeface has no other letters.
const LETTERS = /^[\u0020-\u007e\u00a0-\u00ffẞŒœ–—‘’‚“”„…•‹›−×÷≤≥→←↑↓€]*$/

test.each(languages)("the typeface has every letter of the texts in %s", (_, language) => {
  for (const [key, text] of texts(language, "")) expect(text, key).toMatch(LETTERS)
})

test("quotation marks belong to their language", () => {
  for (const [key, text] of texts(en, "")) expect(text, key).not.toMatch(/["'„]/)
  for (const [key, text] of texts(de, "")) expect(text, key).not.toMatch(/["'”]/)
})

test("a translation says what is still in English", () => {
  const english = new Map(texts(en, ""))
  for (const [name, language] of languages.filter(([name]) => name !== "en")) {
    // Names and short words such as "Figur" and "STL" may be the same.
    const same = [...texts(language, "")].filter(([key, text]) => text === english.get(key) && text.split(" ").length > 2)
    expect(same.map(([key]) => key), `not translated in ${name}`).toEqual([])
  }
})
