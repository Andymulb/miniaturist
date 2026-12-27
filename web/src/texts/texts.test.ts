import { expect, test } from "vitest"

import * as de from "./de"
import * as en from "./en"

/** Every text with its key. Functions get values, so that their words count too. */
function* texts(part: unknown, key: string): Generator<[string, string]> {
  if (typeof part === "string") yield [key, part]
  else if (typeof part === "function") for (const one of [1, 2]) yield [key, String(part(one, one))]
  else for (const [name, inner] of Object.entries(part as object)) yield* texts(inner, `${key}.${name}`)
}

// See README.md: the typeface has no other letters.
const LETTERS = /^[\u0020-\u007e\u00a0-\u00ffẞŒœ–—‘’‚“”„…•‹›−×÷≤≥→←↑↓€]*$/

test.each([
  ["en", en],
  ["de", de],
])("the typeface has every letter of the texts in %s", (_, language) => {
  for (const [key, text] of texts(language, "")) expect(text, key).toMatch(LETTERS)
})

test("quotation marks belong to their language", () => {
  for (const [key, text] of texts(en, "")) expect(text, key).not.toMatch(/["'„]/)
  for (const [key, text] of texts(de, "")) expect(text, key).not.toMatch(/["'”]/)
})
