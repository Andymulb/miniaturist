import { expect, test } from "vitest"

import type { Problem, ProjectFacts, RepairFact } from "@/engine"
import type { Place } from "@/stage"
import { entry, facts } from "@/testing"
import { addedAt, cutBefore, heightOfCut, inputOf, lastRepair, planAt, planFor, suggestionOf } from "./plan"

const thicken = (amount_mm: number, at: Place = [10, 0, 20]): RepairFact => ({
  action: "thicken",
  amount_mm,
  at,
  radius_mm: 6,
})
const leg: Problem = {
  at: [10, 1, 20],
  diameter_mm: 1.1,
  height_mm: 8,
  id: "leg-1",
  problem: "thin_leg",
  repair: thicken(0.676),
  severity: "fails",
  wanted_mm: 2.5,
}
const having = (repairs: RepairFact[], more: Partial<ProjectFacts> = {}) => {
  const { recipe, print_check } = facts()
  return facts({ recipe: { ...recipe, repairs }, print_check: { ...print_check!, problems: [leg] }, ...more })
}

test("a suggestion that nobody has changed is carried out as it is", () => {
  const plan = planFor("leg-1", having([]))!
  expect(plan).toMatchObject({ tool: "thicken", reach: 6, amount: 0.676 })
  expect(inputOf(plan, having([]))).toEqual({ action: "fix", problem: "leg-1" })
})

test("a changed suggestion goes by the middle of its repair, not by the problem", () => {
  const plan = { ...planFor("leg-1", having([]))!, amount: 1 }
  expect(inputOf(plan, having([]))).toEqual({ action: "thicken", at: [10, 0, 20], radius_mm: 6, amount_mm: 1 })
  expect(inputOf({ ...plan, tool: "remove" }, having([]))).toEqual({ action: "remove", at: [10, 1, 20] })
})

test("a suggestion tells how much comes on top of what is there", () => {
  expect(planFor("leg-1", having([thicken(0.4)]))!.amount).toBeCloseTo(0.276)
})

test("a problem that is gone has no plan", () => {
  expect(planFor("leg-2", having([]))).toBeNull()
})

test("another place keeps the tool and its sizes", () => {
  const first = { ...planFor("leg-1", having([]))!, tool: "smooth" as const, reach: 3 }
  const second = planAt([0, 0, 40], having([]), first)
  expect(inputOf(second, having([]))).toEqual({ action: "smooth", at: [0, 0, 40], radius_mm: 3, strength: 0.5 })
  const hole = planAt([1, 1, 1], having([]), { ...first, tool: "close-hole" })
  expect(inputOf(hole, having([]))).toEqual({ action: "close-hole", at: [1, 1, 1], radius_mm: 3 })
})

test("only the largest amount at a place counts, and it fades out", () => {
  const repairs: RepairFact[] = [thicken(0.4), thicken(1, [10, 0, 24.5]), { action: "remove", at: [10, 0, 20] }]
  expect(addedAt([10, 0, 20], repairs)).toBeCloseTo(0.5)
  expect(addedAt([10, 0, 60], repairs)).toBe(0)
})

test("a second cut begins at the first one", () => {
  const before = having([{ action: "cut-flat", amount_mm: 1.5 }])
  const plan = { ...planAt([0, 0, 5], before, null), tool: "cut-flat" as const }
  expect(cutBefore(before.recipe.repairs)).toBe(1.5)
  expect(inputOf(plan, before)).toEqual({ action: "cut-flat", amount_mm: 2.5 })
  // The base is 4 mm high, and the figure stands 1 mm deep in it.
  expect(heightOfCut(plan, before)).toBe(4)
})

test("the last repair tells what really changed", () => {
  const after = (repairs: RepairFact[], count = 1, more: Partial<ProjectFacts> = {}) =>
    lastRepair(having(repairs, { history: [entry("1", { repairs_added: repairs.slice(-count) })], ...more }))
  expect(after([thicken(0.4), thicken(0.9)])?.done).toEqual({ did: "thicken", by_mm: 0.5 })
  expect(
    after([
      { action: "cut-flat", amount_mm: 1 },
      { action: "cut-flat", amount_mm: 3 },
    ])?.done,
  ).toEqual({
    did: "cut-flat",
    by_mm: 2,
  })
  const notes: ProjectFacts["notes"] = [{ note: "took_off", repair: 2, length_mm: 6.4 }]
  expect(after([thicken(1), { action: "remove", at: [0, 0, 9] }], 1, { notes })?.done).toEqual({
    did: "remove",
    length_mm: 6.4,
  })
  expect(after([thicken(0.4), thicken(0.9)], 2)?.done).toEqual({ did: "several", places: 2 })
})

test("after an undo or another change there is nothing to tell", () => {
  const history = [entry("1", { repairs_added: [thicken(1)] })]
  expect(lastRepair(having([thicken(1)], { history, can_redo: 1 }))).toBeNull()
  expect(lastRepair(having([thicken(1)], { history: [...history, entry("2", { turn: 90 })] }))).toBeNull()
})

const onlyThin = (amount_mm: number, at?: Place): RepairFact => {
  const plain = thicken(amount_mm, at)
  return plain.action === "thicken" ? { ...plain, below_mm: 1.2 } : plain
}
const ear: Problem = {
  ...leg,
  id: "ear-1",
  problem: "thin_part",
  length_mm: 5,
  repair: onlyThin(0.6),
  volume_mm3: 2,
} as Problem
const withEar = (repairs: RepairFact[], problem = ear) => {
  const facts = having(repairs)
  return { ...facts, print_check: { ...facts.print_check!, problems: [problem] } }
}

test("nobody knows from the recipe how much came onto a thin part", () => {
  expect(addedAt([10, 0, 20], [onlyThin(1), thicken(0.4)])).toBe(0.4)
  const known = planFor("leg-1", having([]))!
  expect(suggestionOf(known)).toMatchObject({ below: null, hasUnknownAmount: false })
  const thin = planFor("ear-1", withEar([]))!
  expect(suggestionOf(thin)).toMatchObject({ below: 1.2, hasUnknownAmount: true })
  expect(inputOf(thin, withEar([]))).toEqual({ action: "fix", problem: "ear-1" })
  // Whoever moves a slider thickens the place by hand.
  expect(suggestionOf({ ...thin, amount: 0.7 })).toBeNull()
  expect(inputOf({ ...thin, amount: 0.7 }, withEar([]))).toMatchObject({ action: "thicken", amount_mm: 0.7 })
  // The same part again gets a plain ball on top.
  const again = planFor("ear-1", withEar([onlyThin(0.6)], { ...ear, repair: thicken(0.9) }))!
  expect(suggestionOf(again)).toMatchObject({ below: null, hasUnknownAmount: true })
})

test("the last repair names no amount that the page doesn't know", () => {
  const after = (...repairs: RepairFact[]) =>
    lastRepair(having(repairs, { history: [entry("1", { repairs_added: repairs.slice(-1) })] }))?.done
  expect(after(onlyThin(0.6))).toEqual({ did: "strengthen", below_mm: 1.2 })
  expect(after(onlyThin(0.6), thicken(0.9))).toEqual({ did: "thicken", by_mm: null })
  expect(after(onlyThin(0.6, [10, 0, 60]), thicken(0.9))).toEqual({ did: "thicken", by_mm: 0.9 })
})
