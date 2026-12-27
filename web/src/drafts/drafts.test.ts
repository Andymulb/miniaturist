import { expect, test } from "vitest"

import type { Progress } from "@/engine"
import { english as t, german } from "@/testing"
import { doingWords, howFar, newestPage, pagesOf } from "./drafts"

const draft = (number: number) => ({ id: `a-${number}`, model: null, number, photo: "photo-1" })
const progress = (change: Partial<Progress>): Progress => ({
  done: 10,
  draft: null,
  last_draft: null,
  of: 40,
  seconds_left: null,
  ...change,
})
const numbers = (...given: Parameters<typeof pagesOf>) =>
  pagesOf(...given).map((page) => page.map(({ number, draft }) => (draft ? number : -number)))

test("drafts that are still being made have their place already", () => {
  expect(numbers([], null)).toEqual([])
  expect(numbers([], progress({ draft: 1, last_draft: 3 }))).toEqual([[-1, -2, -3]])
  expect(numbers([draft(1)], progress({ draft: 2, last_draft: 3 }))).toEqual([[1, -2, -3]])
  // Its file is there a moment before the next one begins.
  expect(numbers([draft(1), draft(2)], progress({ draft: 2, last_draft: 3 }))).toEqual([[1, 2, -3]])
  const all = [1, 2, 3, 4].map(draft)
  expect(numbers(all, progress({ draft: 5, last_draft: 6 }))).toEqual([
    [1, 2, 3],
    [4, -5, -6],
  ])
  // Somebody has stopped it.
  expect(numbers(all, null)).toEqual([[1, 2, 3], [4]])
})

test("the draft that is being made is in sight", () => {
  const page = (all: number[], now: Progress | null) => newestPage(pagesOf(all.map(draft), now), now)
  expect(page([1, 2, 3], null)).toBe(0)
  // After a round that somebody has stopped, the next one doesn't begin on a page of its own.
  expect(page([1, 2, 3, 4], progress({ draft: 5, last_draft: 7 }))).toBe(1)
  expect(page([1, 2, 3, 4, 5, 6], progress({ draft: 7, last_draft: 7 }))).toBe(2)
  expect(page([1, 2, 3, 4], null)).toBe(1)
})

test("work names its draft, and times only if they are known", () => {
  const second = progress({ draft: 2, last_draft: 3, seconds_left: 350 })
  expect(doingWords("drafting", second, t)).toBe("Draft 2 of 3 is being made")
  expect(howFar("drafting", second, t)).toBe("About 6 more minutes. You can close this window, the work goes on.")
  expect(howFar("drafting", { ...second, seconds_left: null }, t)).toBe("You can close this window, the work goes on.")
  expect(doingWords("finishing", progress({ draft: 2 }), german)).toBe("Entwurf 2 wird ausgearbeitet")
  expect(doingWords("waiting", null, t)).toBe("Waiting for other work")
  const loading = progress({ done: 3.24e9, of: 10.1e9, seconds_left: 20 })
  expect(howFar("loading_ai_model", loading, german)).toMatch(/^3,2.GB von 10,1.GB sind da\. Noch etwa 1 Minute\./)
})
