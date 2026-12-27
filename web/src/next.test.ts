import { expect, test } from "vitest"

import type { DifferenceFact, Next, Part, Problem } from "@/engine"
import { whatNext, type Seen } from "./next"
import { entry, facts, matching } from "./testing"

const seen = (change: Partial<Seen> = {}): Seen => ({
  step: "repair",
  part: "name",
  view: "figure",
  left: new Set(),
  hasFailed: false,
  ...change,
})
const fix: Next = { next: "fix", must: false, count_first: true }
const lookAt: Next = { next: "look_at_differences" }
const last: Next = { next: "count_and_export" }

const leg = (id: string, has_repair = true): Problem => ({
  at: [0, 0, 10],
  diameter_mm: 1.1,
  height_mm: 8,
  id,
  problem: "thin_leg",
  repair: has_repair ? { action: "thicken", amount_mm: 0.4, at: [0, 0, 10], radius_mm: 4 } : null,
  severity: "fails",
  wanted_mm: 2.5,
})
const weak = { ...facts().print_check!, passed: false, problems: [leg("a"), leg("b"), leg("c", false)] }

test("a figure without faults leads through the steps", () => {
  const steps = ["files", "repair", "base", "colours", "export"] as const
  const all = steps.map((step) => whatNext(facts(), seen({ step })).action)
  expect(all).toEqual([
    { do: "go", step: "repair" },
    { do: "go", step: "base" },
    { do: "go", step: "colours" },
    { do: "go", step: "export" },
    { do: "export", anyway: false },
  ])
})

test("without a figure, every step says the same", () => {
  for (const step of ["files", "repair", "base", "colours", "export"] as const) {
    const unmade = facts({ next: [{ next: "make_figure" }], figure: null, print_check: null })
    expect(whatNext(unmade, seen({ step })).action.do).toBe("make_figure")
  }
})

test("a change that leaves no figure can be undone", () => {
  const history = [
    entry("0", { started: true }),
    entry("1", { model: "model-1" }),
    entry("2", { base: { name: "Donaudampfschiff" } }),
    entry("3", { height_mm: 80 }, { undone: true }),
  ]
  const unmade = facts({ next: [{ next: "make_figure" }], history })
  expect(whatNext(unmade, seen({ hasFailed: true })).action).toEqual({ do: "undo", change: "2" })
  const first = facts({ next: [{ next: "make_figure" }] })
  expect(whatNext(first, seen({ hasFailed: true })).action.do).toBe("add_other_model")
})

test("differences come first, and looking at them changes the button", () => {
  const both = facts({ next: [lookAt, fix, last], print_check: weak })
  expect(whatNext(both, seen()).action.do).toBe("look_at_differences")
  const looked = whatNext(both, seen({ view: "photo" }))
  expect(looked.action.do).toBe("leave_differences")

  const left = new Set([looked.leave!])
  const repairs = whatNext(both, seen({ left }))
  expect(repairs.action).toEqual({ do: "fix", places: 2, countFirst: true, inFigure: true })
  expect(whatNext(both, seen({ left, view: "raw" })).action).toMatchObject({ do: "fix", inFigure: false })
  left.add(repairs.leave!)
  expect(whatNext(both, seen({ left })).action).toEqual({ do: "go", step: "base" })
})

test("what was left comes back with another model, but not with another base", () => {
  const before = facts({ next: [fix, last], print_check: weak })
  const left = new Set([whatNext(before, seen()).leave!])
  const named = facts({ ...before, recipe: { ...before.recipe, base: { ...before.recipe.base, name: "Luna" } } })
  expect(whatNext(named, seen({ left })).action.do).toBe("go")
  const other = facts({ ...before, models: [{ draft: null, id: "model-2", in_use: true, original: "luna.stl" }] })
  expect(whatNext(other, seen({ left })).action.do).toBe("fix")
})

test("a new difference is shown even if somebody has left another one as it was", () => {
  const difference = { at: [0, 0, 20], in_photo_px: [120, 300], is_sure: true, kind: "missing", size_mm: 5 } as const
  const differing = (...differences: object[]) => ({
    ...matching({ differences: differences as DifferenceFact[] }),
    next: [lookAt, last],
  })
  const before = differing(difference)
  const left = new Set([whatNext(before, seen({ view: "photo" })).leave!])
  // The base was turned, and with it every place on the figure.
  expect(whatNext(differing({ ...difference, at: [20, 0, 0] }), seen({ left })).action.do).toBe("go")
  const other = { ...difference, at: [30, 0, 60], in_photo_px: [700, 80], size_mm: 11 }
  expect(whatNext(differing(other, difference), seen({ left })).action).toEqual({
    do: "look_at_differences",
    places: 2,
  })
  expect(whatNext(differing(other), seen({ left })).action.do).toBe("look_at_differences")
})

test("even repairs that matter can be left, because no step is locked", () => {
  const must = facts({ next: [{ next: "fix", must: true, count_first: false }], print_check: weak })
  const left = new Set([whatNext(must, seen()).leave!])
  expect(whatNext(must, seen({ left })).action).toEqual({ do: "go", step: "base" })
  expect(whatNext(must, seen({ step: "export" })).action).toEqual({ do: "export", anyway: true })
})

test("a figure that falls over gets its base in step 3, and then its repairs", () => {
  const falls = facts({ next: [{ next: "change_stand" }], print_check: weak })
  expect(whatNext(falls, seen())).toEqual({ action: { do: "widen_base", isThere: false } })
  expect(whatNext(falls, seen({ step: "base" }))).toEqual({ action: { do: "widen_base", isThere: true } })
  const must = facts({ next: [{ next: "fix", must: true, count_first: false }], print_check: weak })
  expect(whatNext(must, seen({ step: "base" })).action).toEqual({ do: "go", step: "repair" })
  const left = new Set([whatNext(must, seen()).leave!])
  expect(whatNext(must, seen({ step: "base", left })).action).toEqual({ do: "go", step: "colours" })
})

test("a figure that only wobbles can stay as it is", () => {
  const wobbles = facts({ next: [{ next: "change_stand" }] })
  const { leave } = whatNext(wobbles, seen({ step: "base" }))
  expect(whatNext(wobbles, seen({ step: "base", left: new Set([leave!]) })).action).toEqual({
    do: "go",
    step: "colours",
  })
})

test("the first step asks only how the figure stands", () => {
  const leans = facts({ next: [{ next: "look_how_it_stands" }] })
  expect(whatNext(leans, seen({ step: "files" })).action.do).toBe("show_up")
  const lies = facts({ next: [{ next: "turn_up", up: "y", only_if_from_side: false }] })
  expect(whatNext(lies, seen({ step: "files" }))).toEqual({ action: { do: "turn_up", up: "y", isSure: true } })
  const maybe = facts({ next: [{ next: "turn_up", up: "y", only_if_from_side: true }, last] })
  expect(whatNext(maybe, seen({ step: "files" })).leave).toBeDefined()
  expect(whatNext(facts({ next: [fix, last] }), seen({ step: "files" })).action).toEqual({ do: "go", step: "repair" })
})

test("a figure that doesn't fit its own photo leads to another draft, and one can leave that", () => {
  const unclear = facts({ next: [{ next: "choose_another_draft" }, fix, last] })
  const { action, leave } = whatNext(unclear, seen())
  expect(action).toEqual({ do: "choose_another_draft" })
  expect(whatNext(unclear, seen({ left: new Set([leave!]) })).action.do).toBe("fix")
})

test("a cut-out that fits from nowhere is named", () => {
  const photo = { camera: null, differences: [], is_steep: false, measurement_error_mm: 2, up: null }
  const unclear = facts({
    next: [{ next: "check_cut_out" }],
    photo_match: {
      depth_checked: false,
      turn_to_front: null,
      photos: [
        { ...photo, photo: "photo-1", verdict: "several_places" },
        { ...photo, photo: "photo-2", verdict: "no_fit" },
      ],
    },
  })
  expect(whatNext(unclear, seen()).action).toEqual({ do: "correct_cut_out", photo: "photo-2" })
})

test("a foot in the air comes before the repairs, in both steps, and may stay there", () => {
  const problem = { at: [0, 0, 9] as [number, number, number], severity: "fails" as const }
  const hangs = { ...problem, id: "a", problem: "foot_hangs" as const, feet: 1, gap_mm: 9 }
  const check = { ...weak!, problems: [{ ...hangs, repair: { action: "fit" as const, part: "stand" as const } }] }
  const told = facts({ next: [{ next: "fit", part: "stand" }, last], print_check: check })
  const found = whatNext(told, seen())
  expect(found.action).toEqual({ do: "fit", part: "stand", problem: "a" })
  expect(whatNext(told, seen({ step: "base" }))).toEqual(found)
  expect(whatNext(told, seen({ left: new Set([found.leave!]) })).action).toEqual({ do: "go", step: "base" })
})

test("in step 3, the fault of the open part comes before the others", () => {
  const problem = { severity: "fails" as const, at: [0, 0, 4] as [number, number, number] }
  const small = { ...problem, id: "a", problem: "beside_base" as const, feet: 1, over_mm: 3 }
  const over = { ...problem, id: "b", problem: "name_over_edge" as const, over_mm: 5 }
  const fit = <P extends Part>(part: P) => ({ action: "fit" as const, part })
  const check = {
    ...weak!,
    problems: [
      { ...small, repair: fit("base") },
      { ...over, repair: fit("name") },
    ],
  }
  const told = facts({
    next: [{ next: "fit", part: "base" }, { next: "fit", part: "name" }, last], // prettier-ignore
    print_check: check,
  })
  const at = (part: Part) => whatNext(told, seen({ step: "base", part })).action
  expect(["stand", "base", "name"].map((part) => at(part as Part))).toMatchObject([
    { do: "fit", part: "base", problem: "a" },
    { do: "fit", part: "base", problem: "a" },
    { do: "fit", part: "name", problem: "b" },
  ])
})

test("a change to another method in step 4 leads back to what the print can't do any more", () => {
  const weakNow = facts({ next: [{ ...fix, must: true }, last], print_check: weak })
  const { action, leave } = whatNext(weakNow, seen())
  expect(action.do).toBe("fix")
  // Whoever has left it goes on, but with another method it is about other places.
  const left = new Set([leave!])
  expect(whatNext(weakNow, seen({ step: "colours", left })).action).toEqual({ do: "go", step: "export" })
  const changed = { ...weakNow, recipe: { ...weakNow.recipe, method: "print-service" as const } }
  expect(whatNext(changed, seen({ step: "colours", left })).action).toEqual({ do: "go", step: "repair" })
})
