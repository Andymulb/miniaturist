import { expect, test } from "vitest"

import type { DifferenceFact, PhotoFact } from "@/engine"
import { english as t, facts, matching } from "@/testing"
import { differenceWords, photoState } from "./words"

const difference: DifferenceFact = {
  at: [0, 0, 20],
  in_photo_px: [100, 100],
  is_sure: true,
  kind: "missing",
  size_mm: 5,
}
const photo = facts().photos[0]

test("a guess never sounds like something measured", () => {
  expect(differenceWords(difference, t)).toEqual({ title: "5\u00a0mm missing", ring: "5\u00a0mm missing" })
  expect(differenceWords({ ...difference, is_sure: false, kind: "extra" }, t)).toEqual({
    title: "5\u00a0mm may be too much",
    ring: "5\u00a0mm too much?",
  })
})

test("a photo tells why it has no answer", () => {
  const state = (one: Partial<PhotoFact>) => photoState(photo, matching(one), t)
  expect(state({}).title).toBe(t.photo.noDifference("1.5\u00a0mm"))
  expect(state({ differences: [difference] })).toEqual({ tone: "problem", title: "5\u00a0mm missing" })
  expect(state({ verdict: "no_fit" })).toMatchObject({ tone: "guess", title: t.photo.noFit })
  expect(state({ verdict: "several_places" })).toMatchObject({ title: t.photo.severalPlaces, why: t.photo.severalWhy })
  expect(state({ up: "x", differences: [difference] }).title).toBe(t.photo.otherSideUp)
  expect(photoState({ ...photo, cut_out: { subjects: [] } }, facts(), t).title).toBe(t.photo.noSubject)
  expect(photoState(photo, facts(), t).title).toBe(t.repair.notChecked)
})
