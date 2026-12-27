import { expect, test } from "vitest"

import type { DifferenceFact, PhotoAnswer, Problem } from "@/engine"
import { photoAnswer, printAnswer, printWords } from "./answers"
import { english as en, facts, german as de, matching } from "./testing"

const falls: Problem = {
  at: [0, 0, 60],
  degrees: 7.6,
  id: "falls",
  problem: "topples",
  repair: null,
  severity: "warning",
}

test("a figure that passed with warnings doesn't look as good as one without", () => {
  const check = facts().print_check!
  expect(printAnswer(facts(), false, en).tone).toBe("passed")
  const wobbles = facts({ print_check: { ...check, warnings: 1, problems: [falls] } })
  expect(printAnswer(wobbles, false, en)).toMatchObject({ tone: "warning", words: "Passed, 1 warning", more: "" })
  expect(printWords(wobbles, en)).toBe("Passed, 1 warning. Falls over when tipped by 7.6°.")
  const broken = facts({ print_check: { ...check, passed: false, problems: [{ ...falls, severity: "fails" }] } })
  expect(printAnswer(broken, false, en).tone).toBe("problem")
  const both = facts({ print_check: { ...broken.print_check!, warnings: 1, problems: [falls, falls] } })
  expect(printAnswer(both, false, en)).toMatchObject({ words: "Not passed: 1 problem", more: "1 warning" })
})

test("a photo that says nothing takes the tick from the one that matches", () => {
  const answer = (change: Partial<PhotoAnswer>, t = en) =>
    photoAnswer(facts({ photo_answer: { ...facts().photo_answer, ...change } as PhotoAnswer }), false, t)
  expect(answer({})).toMatchObject({ tone: "passed", words: "Outline matches to within 1.4\u00a0mm" })
  expect(answer({ unclear: 1 })).toMatchObject({
    tone: "guess",
    words: "Outline matches to within 1.4\u00a0mm, but 1 photo is unclear",
  })
  expect(answer({ unclear: 2 }, de).words).toBe("Umriss passt bis auf 1,4\u00a0mm, aber 2 Fotos sind unklar")
})

test("the answer counts the places where the outline is unsure", () => {
  const place: DifferenceFact = { at: [0, 0, 20], in_photo_px: [1, 1], is_sure: false, kind: "missing", size_mm: 5.6 }
  const unsure = (...places: DifferenceFact[]) =>
    photoAnswer(
      {
        ...matching({ differences: places }),
        photo_answer: { answer: "matches", may_differ: place, unclear: 1, within_mm: 1.4 },
      },
      false,
      de,
    )
  const one = "Umriss passt bis auf 1,4\u00a0mm, 1 Stelle unsicher"
  expect(unsure({ ...place, at: [0, 0, 20] })).toMatchObject({ tone: "guess", words: one })
  const two = unsure({ ...place, at: [0, 0, 20] }, { ...place, at: [40, 0, 20] })
  expect(two.words).toBe("Umriss passt bis auf 1,4\u00a0mm, 2 Stellen unsicher")
})
