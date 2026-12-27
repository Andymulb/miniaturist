import { expect, test } from "vitest"

import type { DifferenceFact } from "@/engine"
import { matching } from "@/testing"
import { differencesOf } from "./match"

const difference: DifferenceFact = {
  at: [0, 0, 20],
  in_photo_px: [100, 100],
  is_sure: true,
  kind: "missing",
  size_mm: 5,
}

test("what two photos see at the same place counts once", () => {
  const near = { ...difference, at: [1, 0, 21] as DifferenceFact["at"], size_mm: 4.2 }
  const elsewhere = { ...difference, at: [30, 0, 5] as DifferenceFact["at"], is_sure: false, size_mm: 8 }
  const found = differencesOf(
    matching({ differences: [near] }, { photo: "photo-2", differences: [elsewhere, difference] }),
  )
  expect(found.map(({ photo, index }) => [photo, index])).toEqual([
    ["photo-2", 1],
    ["photo-2", 0],
  ])
})

test("as long as another side is up in the photo, there are no differences", () => {
  expect(differencesOf(matching({ up: "z", differences: [difference] }))).toHaveLength(1)
  expect(differencesOf(matching({ up: "x", differences: [difference] }))).toEqual([])
})
