import { expect, test } from "vitest"

import type { Failure } from "@/engine"
import { failureWords } from "./failures"
import { english, german } from "./testing"

const both = (why: Failure, input?: unknown) =>
  [english, german].map((t) => failureWords({ why, message: "It was stopped.", input }, t))

test("a refusal says what is possible", () => {
  expect(both({ refusal: "out_of_range", name: "height_mm", from: 5, to: 300 })).toEqual([
    "Height: from 5\u00a0mm to 300\u00a0mm is possible.",
    "Höhe: Möglich sind 5\u00a0mm bis 300\u00a0mm.",
  ])
  const depth = both({ refusal: "out_of_range", name: "sink_mm", from: 0.3, to: 1.25 })[1]
  expect(depth).toBe("Tiefe im Sockel: Möglich sind 0,3\u00a0mm bis 1,2\u00a0mm.")
  expect(both({ refusal: "out_of_range", name: "strength", from: 0, to: 1 })[0]).toBe(
    "Strength: from 0 to 1 is possible.",
  )
  expect(both({ refusal: "no_space", needed_bytes: 12_084_000_000, free_bytes: 3e9 })[1]).toContain("12,1\u00a0GB")
  expect(both({ refusal: "too_long", highest_mm: 41.5, length_mm: 400 })[1]).toContain("41,5\u00a0mm")
})

test("a repair without effect tells what to do with this tool", () => {
  expect(both({ refusal: "no_effect" }, { action: "close-hole" })[0]).toContain("no hole")
  expect(both({ refusal: "no_effect" }, { action: "smooth" })[0]).toBe(english.failures.noEffect.other)
})

test("only for the rest the page repeats the sentence of the engine", () => {
  expect(both({ refusal: "other" })[1]).toBe("Die App meldet auf Englisch: It was stopped.")
  expect(both({ refusal: "no_figure" })[1]).toBe(german.failures.no_figure)
})
