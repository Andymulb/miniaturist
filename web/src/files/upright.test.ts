import { expect, test } from "vitest"

import { facts } from "@/testing"
import { uprightWith } from "./upright"

test("a figure whose right side was up all along stays as it is", () => {
  expect(uprightWith("z", facts())).toBeNull()
  expect(uprightWith("z", facts({ notes: [{ note: "levelled", degrees: 4 }] }))).toBeNull()
})

test("a figure that couldn't be set on its feet leans on purpose, or another side is up", () => {
  const leaning = facts({ notes: [{ note: "not_levelled", degrees: 40 }] })
  expect(uprightWith("z", leaning)).toEqual({ level: false })
  expect(uprightWith("-y", leaning)).toEqual({ up: "-y" })
})
