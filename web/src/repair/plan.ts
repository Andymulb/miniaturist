import type { Caller, Operations, ProjectFacts, RepairFact } from "@/engine"
import { falloff, type Place } from "@/stage"

export const TOOLS = ["thicken", "smooth", "close-hole", "remove", "cut-flat"] as const
export type Tool = (typeof TOOLS)[number]

/** What a person is about to do at a place of the figure. All lengths are mm. */
export interface Plan {
  tool: Tool
  at: Place
  /** The middle of the hole. A click into a hole hits whatever lies behind it, so this is another place. */
  hole: Place | null
  /** Radius of the area. */
  reach: number
  /** Material on each side, on top of what earlier repairs have added there. */
  amount: number
  /** For "smooth", from 0 to 1. */
  strength: number
  /** How much comes off the underside. */
  cut: number
  /** What the print check suggests for a problem. As long as nobody changes it, the engine carries out exactly that. */
  suggested: Suggested | null
}

interface Suggested {
  problem: string
  at: Place
  reach: number
  amount: number
  /** It adds material only where the figure is thinner than this. Null if it does so everywhere in the area. */
  below: number | null
  /** The engine knows how much comes on top there. The page doesn't, so it names no amount. */
  hasUnknownAmount: boolean
}

/** The most that the engine adds at a place on each side, and the least that any amount can be. */
const THICKEST = 5
export const LEAST = 0.1
/** Below this, a repair has no area to speak of. */
export const SMALLEST_REACH = 0.5

type Known = Pick<ProjectFacts, "recipe" | "print_check">

/** Begins at a place. If another place was chosen before, the tool and its sizes stay. */
export function planAt(at: Place, { recipe }: Known, before: Plan | null): Plan {
  if (before) return { ...before, at, hole: before.tool === "close-hole" ? at : null, suggested: null }
  const reach = Math.max(recipe.height_mm / 12, SMALLEST_REACH)
  return { tool: "thicken", at, hole: null, reach, amount: 0.4, strength: 0.5, cut: 1, suggested: null }
}

/** Begins at a problem, with the sizes that the print check suggests. Null if the figure has no such problem any more. */
export function planFor(problem: string, facts: Known): Plan | null {
  const found = facts.print_check?.problems.find(({ id }) => id === problem)
  if (!found) return null
  const plan = planAt(found.at, facts, null)
  const { repair } = found
  if (repair?.action !== "thicken" || !repair.at) return plan
  // The engine counts a suggestion from the raw model, but what a person asks for from what is there now.
  const amount = Math.max(repair.amount_mm - addedAt(repair.at, facts.recipe.repairs), LEAST)
  const below = repair.below_mm ?? null
  const hasUnknownAmount = below !== null || isStrengthened(repair.at, facts.recipe.repairs)
  const suggested = { problem, at: repair.at, reach: repair.radius_mm, amount, below, hasUnknownAmount }
  return { ...plan, reach: suggested.reach, amount, suggested }
}

/** The suggestion of a plan, as long as nobody has changed it. */
export const suggestionOf = ({ tool, suggested, reach, amount }: Plan): Suggested | null =>
  tool === "thicken" && suggested?.reach === reach && suggested.amount === amount ? suggested : null

/** The middle of the area that a plan works on. */
export function middleOf({ tool, at, hole, suggested }: Plan): Place {
  if (tool === "close-hole") return hole ?? at
  return tool === "thicken" && suggested ? suggested.at : at
}

/** What the operation "repair" gets to carry out a plan. */
export function inputOf(plan: Plan, facts: Known): Omit<Operations["repair"], "project"> {
  const { tool, reach: radius_mm, amount, strength, cut } = plan
  const at = middleOf(plan)
  const suggestion = suggestionOf(plan)
  switch (tool) {
    case "thicken":
      return suggestion
        ? { action: "fix", problem: suggestion.problem }
        : { action: tool, at, radius_mm, amount_mm: amount }
    case "smooth":
      return { action: tool, at, radius_mm, strength }
    case "close-hole":
      return { action: tool, at, radius_mm }
    case "remove":
      return { action: tool, at }
    case "cut-flat":
      // The engine counts from the underside that the figure had at first.
      return { action: tool, amount_mm: cutBefore(facts.recipe.repairs) + cut }
  }
}

/** The most that a repair can add at a place on each side. */
function mostAt(place: Place, repair: RepairFact): number {
  if (repair.action !== "thicken" || !repair.at) return 0
  const [x, y, z] = repair.at.map((value, i) => value - place[i])
  return repair.amount_mm * falloff(Math.hypot(x, y, z), repair.radius_mm)
}

const isOnlyForThin = (repair: RepairFact) => repair.action === "thicken" && repair.below_mm != null

/**
 * How much material repairs have added at a place on each side. Of several, only the one that adds most counts. Those that
 * only thicken what is too thin are left out: only the engine knows how much they have added.
 */
export const addedAt = (place: Place, repairs: RepairFact[]): number =>
  Math.max(0, ...repairs.filter((repair) => !isOnlyForThin(repair)).map((repair) => mostAt(place, repair)))

/** Whether a repair that only thickens what is too thin reaches a place. */
const isStrengthened = (place: Place, repairs: RepairFact[]) =>
  repairs.some((repair) => isOnlyForThin(repair) && mostAt(place, repair) > 0)

/** How much more the engine can add at the place of a plan. */
export const mostMaterial = (plan: Plan, { recipe }: Known) =>
  Math.max(THICKEST - addedAt(middleOf(plan), recipe.repairs), 0)

/** How much earlier cuts have taken off the underside. */
export const cutBefore = (repairs: RepairFact[]) =>
  Math.max(0, ...repairs.map((repair) => (repair.action === "cut-flat" ? repair.amount_mm : 0)))

/** Height of a cut on the figure as it stands now. */
export function heightOfCut({ cut }: Plan, { recipe, print_check }: Known): number {
  const top = print_check?.base_top_mm ?? 0
  return (top > 0 ? top - recipe.base.sink_mm : 0) + cut
}

/** What the last change has repaired. `by_mm` is what really came on top, null if the page can't know it. */
export type Done =
  | { did: "strengthen"; below_mm: number }
  | { did: "thicken"; by_mm: number | null }
  | { did: "cut-flat"; by_mm: number }
  | { did: "remove"; length_mm: number | null }
  | { did: "smooth" | "close-hole" }
  | { did: "several"; places: number }

/** Null if the last change was something else. */
export function lastRepair(facts: ProjectFacts): { done: Done; by: Caller } | null {
  const last = facts.history.findLast(({ undone }) => !undone)
  const added = last?.changed.repairs_added ?? []
  if (!last || added.length === 0 || facts.can_redo > 0) return null
  return { done: doneBy(added, facts), by: last.by }
}

/** How long the part was that a repair has taken off. Null if that repair doesn't count any more. */
export function lengthOf(repair: RepairFact, { recipe: { repairs }, notes }: Pick<ProjectFacts, "recipe" | "notes">) {
  const number = repairs.findLastIndex((it) => JSON.stringify(it) === JSON.stringify(repair)) + 1
  const note = notes.find((note) => note.note === "took_off" && note.repair === number)
  return note?.note === "took_off" ? note.length_mm : null
}

function doneBy(added: RepairFact[], facts: ProjectFacts): Done {
  const { repairs } = facts.recipe
  if (added.length > 1) return { did: "several", places: added.length }
  const [repair] = added
  const before = repairs.slice(0, -1)
  switch (repair.action) {
    case "thicken":
      if (repair.below_mm) return { did: "strengthen", below_mm: repair.below_mm }
      if (!repair.at) return { did: "thicken", by_mm: repair.amount_mm }
      if (isStrengthened(repair.at, before)) return { did: "thicken", by_mm: null }
      return { did: "thicken", by_mm: repair.amount_mm - addedAt(repair.at, before) }
    case "cut-flat":
      return { did: "cut-flat", by_mm: repair.amount_mm - cutBefore(before) }
    case "remove":
      return { did: "remove", length_mm: lengthOf(repair, facts) }
    default:
      return { did: repair.action }
  }
}
