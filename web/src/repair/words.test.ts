import { expect, test } from "vitest"

import type { Problem, RepairFact } from "@/engine"
import { english as en, entry, facts, german as de } from "@/testing"
import { planFor } from "./plan"
import {
  kindsOf,
  kindWords,
  lastRepairWords,
  noteWords,
  planWords,
  problemWords,
  ruleWords,
  toolWords,
} from "./words"

const place = { at: [0, 0, 9] as Problem["at"], id: "one", repair: null, severity: "warning" as const }
const leg = (diameter_mm: number): Problem => ({
  ...place,
  problem: "thin_leg",
  diameter_mm,
  height_mm: 5,
  wanted_mm: 2.5,
})
const part: Problem = { ...place, problem: "thin_part", length_mm: 3.4, volume_mm3: 2, wanted_mm: 1.2 }

test("nobody can take a length for a thickness", () => {
  expect(problemWords(part, en)).toEqual({
    title: "Thin part, 3.4\u00a0mm long",
    more: "Thinner than 1.2\u00a0mm",
    ring: "3.4\u00a0mm long",
  })
  expect(problemWords(leg(1.4), de)).toEqual({
    title: "Bein 1,4\u00a0mm",
    more: "2,5\u00a0mm wären sicherer",
    ring: "1,4\u00a0mm dick",
  })
})

test("a leg that seems as thick as it should be is just under", () => {
  expect(problemWords(leg(2.48), en).title).toBe("Leg just under 2.5\u00a0mm")
})

test("several places of a kind share one line, unless some are worse", () => {
  const bad = { ...leg(0.9), severity: "fails" as const }
  const kinds = kindsOf([bad, leg(1.6), part, leg(1.9), part])
  expect(kinds.map((kind) => kind.length)).toEqual([1, 2, 2])
  expect(kindWords(kinds[1], en)).toEqual({
    title: "2 legs, 1.6 to 1.9\u00a0mm thick",
    more: "2.5\u00a0mm would be safer",
  })
  expect(kindWords(kinds[2], de)).toEqual({ title: "2 dünne Teile", more: "Dünner als 1,2\u00a0mm" })
  const title = (...legs: number[]) => kindWords(legs.map(leg), en).title
  expect(title(1.6, 1.61)).toBe("2 legs, 1.6\u00a0mm thick")
  expect(title(2.3, 2.48)).toBe("2 legs, 2.3 to just under 2.5\u00a0mm thick")
  expect(title(2.47, 2.48)).toBe("2 legs, just under 2.5\u00a0mm thick")
})

test("a problem says more than a warning", () => {
  expect(problemWords({ ...leg(1.1), severity: "fails" }, en).more).toBe("Will probably break")
  expect(problemWords({ ...place, problem: "topples", degrees: -2, severity: "fails" }, en).title).toBe("Falls over")
  expect(problemWords({ ...place, problem: "hidden_cavity", volume_mm3: 1540 }, en).title).toBe(
    "Hollow space of 1.5\u00a0cm³",
  )
})

test("the list names only the rules of thumb that it uses", () => {
  const rule = (problems: Problem[]) => ruleWords({ ...facts().print_check!, accuracy_mm: 0.2, problems }, en)
  expect(rule([])).toBe("Measured to ±0.2\u00a0mm.")
  expect(rule([leg(1), leg(2)])).toBe("Measured to ±0.2\u00a0mm. The 2.5\u00a0mm are a rule of thumb.")
  expect(rule([part, leg(2)])).toBe("Measured to ±0.2\u00a0mm. The 2.5\u00a0mm and the 1.2\u00a0mm are rules of thumb.")
})

test("what stands wrong is told with its distance", () => {
  const hangs = (feet: number): Problem => ({ ...place, problem: "foot_hangs", feet, gap_mm: 9.52 })
  expect(problemWords(hangs(1), en).title).toBe("1 foot hangs 9.5\u00a0mm above the base")
  expect(problemWords(hangs(2), de, false).title).toBe("2 Füße hängen in der Luft, bis zu 9,5\u00a0mm über dem Boden")
  const beside = (feet: number) => problemWords({ ...place, problem: "beside_base", feet, over_mm: 8 }, en).title
  expect([0, 1, 3].map(beside)).toEqual([
    "The figure reaches 8\u00a0mm over the edge of the base",
    "1 foot reaches 8\u00a0mm over the edge of the base",
    "3 feet reach 8\u00a0mm over the edge of the base",
  ])
})

test("only the legs that were changed are told", () => {
  const legs = (longer_mm: number, shorter_mm: number) =>
    noteWords({ note: "legs_fitted", longer_mm, shorter_mm }, facts(), en)
  expect(legs(4.4, 3.7)).toBe("For that, legs were made up to 4.4\u00a0mm longer and up to 3.7\u00a0mm shorter.")
  expect(legs(0, 3.7)).toBe("For that, legs were made up to 3.7\u00a0mm shorter.")
})

test("a guess about the surface is never rounded up", () => {
  expect(noteWords({ note: "made_up", at: [0, 0, 0], share: 0.129 }, facts(), en)).toContain("12\u00a0%")
})

test("the last repair is named, and the agent that did it", () => {
  const repair = { action: "smooth", at: [0, 0, 9], radius_mm: 4, strength: 0.5 } as const
  const { recipe } = facts()
  const done = (by?: { kind: "agent"; name: string }) =>
    lastRepairWords(
      facts({
        recipe: { ...recipe, repairs: [{ ...repair, at: [0, 0, 9] }] },
        history: [{ ...entry("1", { repairs_added: [{ ...repair, at: [0, 0, 9] }] }), ...(by && { by }) }],
      }),
      en,
    )
  expect(done()).toBe("Smoothed")
  expect(done({ kind: "agent", name: "Claude" })).toBe("Claude: Smoothed")
})

test("what only strengthens a thin part names no amount", () => {
  const repair = { action: "thicken", at: [0, 0, 9], radius_mm: 4, amount_mm: 0.6, below_mm: 1.2 } as RepairFact
  const { recipe, print_check } = facts()
  const known = (repairs: RepairFact[], suggested = repair) =>
    facts({
      recipe: { ...recipe, repairs },
      print_check: { ...print_check!, problems: [{ ...part, repair: suggested }] },
      history: [entry("1", { repairs_added: repairs.slice(-1) })],
    })
  const plan = planFor("one", known([]))!
  expect(planWords(plan, en)).toBe("Strengthen here")
  expect(toolWords(plan, en)).toBe("Adds material only where it is thinner than 1.2\u00a0mm.")
  expect(toolWords(plan, de)).toBe("Trägt nur dort Material auf, wo es dünner als 1,2\u00a0mm ist.")
  expect(planWords({ ...plan, amount: 0.4 }, en)).toBe("Thicken by 0.4\u00a0mm")
  expect(toolWords({ ...plan, amount: 0.4 }, en)).toBe(en.repair.toolWhat.thicken)
  expect(lastRepairWords(known([repair]), en)).toBe("Strengthened what was thinner than 1.2\u00a0mm")
  expect(lastRepairWords(known([repair]), de)).toBe("Verstärkt, was dünner als 1,2\u00a0mm war")

  const plain = { action: "thicken", at: [0, 0, 9], radius_mm: 4, amount_mm: 0.9 } as RepairFact
  expect(planWords(planFor("one", known([repair], plain))!, de)).toBe("Hier verstärken")
  expect(lastRepairWords(known([repair, plain]), en)).toBe("Thickened here")
  expect(lastRepairWords(known([repair, plain]), de)).toBe("Hier verdickt")
})
