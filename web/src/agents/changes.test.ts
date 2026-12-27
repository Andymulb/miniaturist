import { expect, test } from "vitest"

import type { Caller, Export } from "@/engine"
import { entry } from "@/testing"
import { newsOf, seenSoFar, whereIs } from "./changes"

const claude: Caller = { kind: "agent", name: "Claude Code" }
const at = (second: number) => `2027-01-03T14:05:0${second}Z`
const by = (who: "me" | "agent", id: string, second: number, undone = false) =>
  entry(id, { height_mm: 60 }, { by: who === "agent" ? claude : { kind: "person" }, time: at(second), undone })
const written = (second: number): Export => ({
  by: claude,
  change: "1",
  confirmed: true,
  file: "/a.3mf",
  time: at(second),
})

test("news are what an agent did after the page was opened", () => {
  const seen = seenSoFar({ history: [by("agent", "1", 1)], exports: [] })
  const news = (history = [by("agent", "1", 1)], exports: Export[] = []) => newsOf({ history, exports }, seen)
  expect(news()).toBeNull()
  expect(news([by("agent", "1", 1), by("agent", "2", 2)])).toMatchObject({ id: "2" })
  // Taking it back leads to what is known already, and an own change is no news.
  expect(news([by("agent", "1", 1), by("agent", "2", 2, true)])).toBeNull()
  expect(news([by("agent", "2", 2), by("me", "3", 3)])).toBeNull()
  // An export comes after the change that it holds, even within the same second.
  expect(news([by("agent", "2", 2)], [written(2)])).toMatchObject({ file: "/a.3mf" })
  expect(news([by("agent", "2", 3)], [written(2)])).toMatchObject({ id: "2" })
})

test("a change is shown where it is", () => {
  expect(whereIs({ photos_added: ["photo-1", "photo-2"] })).toEqual({ photo: "photo-2", places: [] })
  expect(whereIs({ model: "model-1", photos_added: ["photo-1"] }).photo).toBeUndefined()
  const cut = { action: "cut-flat", amount_mm: 2 } as const
  const hole = { action: "close-hole", at: [1, 2, 3], radius_mm: 2 } as never
  expect(whereIs({ repairs_added: [cut, hole] }).places).toEqual([[1, 2, 3]])
  expect(whereIs({ base: { name: "Luna" } })).toEqual({ places: [] })
})
