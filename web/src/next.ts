import type { Step } from "@/address"
import { partOf } from "@/base/faults"
import type { Next, Part, ProjectFacts, Up } from "@/engine"
import { differencesOf, photosOf, type Spotted } from "@/photo/match"

/** What there is to see: the finished figure, the figure over its photo, or the model as it came. */
export type View = "figure" | "photo" | "raw"

/** What the filled button does. */
export type Action =
  | { do: "make_figure" }
  /** The figure can't be made any more since this change. */
  | { do: "undo"; change: string }
  /** It isn't sure if the photo can also have been taken from above. */
  | { do: "turn_up"; up: Up; isSure: boolean }
  | { do: "show_up" }
  | { do: "mark_subject"; photo: string }
  | { do: "correct_cut_out"; photo: string }
  /** The figure doesn't fit the photo that its 3D model was made from. */
  | { do: "choose_another_draft" }
  | { do: "add_photo" }
  | { do: "compare" }
  | { do: "look_at_differences"; places: number }
  /** After a look at the differences. Another model could help, but hardly anybody has one. */
  | { do: "leave_differences" }
  /** Instead of a model that gives no figure. */
  | { do: "add_other_model" }
  /** Leads to step 3. As soon as somebody is there, it does it. */
  | { do: "widen_base"; isThere: boolean }
  | { do: "look_at"; problem: string }
  /** Lets the app set a part by itself again that spoils the print. */
  | { do: "fit"; part: Part; problem: string }
  /** Only in the figure one sees the places, and only there a click opens the tools. */
  | { do: "fix"; places: number; countFirst: boolean; inFigure: boolean }
  | { do: "go"; step: Step }
  | { do: "export"; anyway: boolean }

export interface WhatNext {
  action: Action
  /** Set if a person may go on without it. Goes into `Seen.left` then. */
  leave?: string
}

/** What only this window knows. */
export interface Seen {
  step: Step
  /** What is open in step 3. */
  part: Part
  view: View
  /** What the person left as it is. */
  left: ReadonlySet<string>
  /** The figure could not be made. */
  hasFailed: boolean
}

/** What the filled button of a step says: what the engine advises there, and what the person has seen and left already. */
export function whatNext(facts: ProjectFacts, seen: Seen): WhatNext {
  const [first] = facts.next
  if (first.next === "make_figure") return { action: seen.hasFailed ? wayBack(facts) : { do: "make_figure" } }

  const open = facts.next.filter((next) => !seen.left.has(keyOf(next, facts)))
  // Whoever came to put it on a wider base, or has just changed to a print service, still has the repairs before them.
  const isWeak = open.some((next) => next.next === "look_at" || (next.next === "fix" && next.must))
  if (seen.step === "files") {
    const stand = open.find(({ next }) => next === "turn_up" || next === "look_how_it_stands")
    return stand ? withLeave(stand, facts, seen) : { action: { do: "go", step: "repair" } }
  }
  if (seen.step === "repair") {
    return open.length > 0 ? withLeave(open[0], facts, seen) : { action: { do: "go", step: "base" } }
  }
  if (seen.step === "base") {
    // What is wrong with the open part comes first.
    const mine = open.find((next) => next.next === "fit" && partOf(problemOf(next.part, facts)) === seen.part)
    const stand = mine ?? open[0]
    if (stand?.next === "change_stand" || stand?.next === "fit") return withLeave(stand, facts, seen)
    return { action: { do: "go", step: isWeak ? "repair" : "colours" } }
  }
  // Colours are never needed.
  if (seen.step === "colours") return { action: { do: "go", step: isWeak ? "repair" : "export" } }
  return { action: { do: "export", anyway: !facts.print_check?.passed } }
}

/** Out of a state that gives no figure. Another model helps if there never was a figure of this one. */
function wayBack({ history }: ProjectFacts): Action {
  const last = history.findLast(({ undone }) => !undone)
  if (!last || last.changed.started || last.changed.photos_added?.length || last.changed.model) {
    return { do: "add_other_model" }
  }
  return { do: "undo", change: last.id }
}

/**
 * Names something that a person left as it is. Whoever left the differences of one model hasn't seen those of the next,
 * nor a new one that a repair has made. But another base or name brings nothing back.
 */
function keyOf(step: Next, facts: ProjectFacts): string {
  const { next } = step
  const { recipe, photos } = facts
  const { height_mm, method, placement } = recipe
  const model = modelInUse(facts)?.id
  const differences = next === "look_at_differences" ? sureDifferences(facts).map(roughly) : []
  const cutOuts = photos.map(({ id, cut_out }) => [id, cut_out])
  return JSON.stringify([
    next === "fit" ? step.part : next,
    model,
    height_mm,
    method,
    placement.up,
    cutOuts,
    differences,
  ])
}

/** Where a difference is in its photo, so that turning the figure makes no other one of it. A few pixels don't matter. */
const roughly = ({ photo, difference: { kind, in_photo_px } }: Spotted) =>
  [photo, kind, ...in_photo_px.map((pixel) => Math.round(pixel / 100))].join(" ")

/** What only a person can decide. */
const OPINIONS: Next["next"][] = [
  "fit",
  "look_at_differences",
  "fix",
  "look_at",
  "choose_another_draft",
  "check_cut_out",
  "add_photo",
]

function withLeave(next: Next, facts: ProjectFacts, seen: Seen): WhatNext {
  const action = actionFor(next, facts, seen)
  const isUp = next.next === "turn_up" && next.only_if_from_side
  const isOpinion = OPINIONS.includes(next.next)
  const isWobbly = next.next === "change_stand" && facts.print_check?.passed
  return isUp || isOpinion || isWobbly ? { action, leave: keyOf(next, facts) } : { action }
}

function actionFor(next: Next, facts: ProjectFacts, { view, step }: Seen): Action {
  switch (next.next) {
    case "add_model":
    case "make_drafts":
    case "choose_draft":
      // Without a 3D model, there is `ModelPanel` instead.
      return { do: "add_other_model" }
    case "make_figure":
      return { do: "make_figure" }
    case "turn_up":
      return { do: "turn_up", up: next.up, isSure: !next.only_if_from_side }
    case "look_how_it_stands":
      return { do: "show_up" }
    case "look_at_differences":
      return view === "photo"
        ? { do: "leave_differences" }
        : { do: "look_at_differences", places: sureDifferences(facts).length }
    case "change_stand":
      return { do: "widen_base", isThere: step === "base" }
    case "look_at":
      return { do: "look_at", problem: next.problem }
    case "fit":
      return { do: "fit", part: next.part, problem: problemOf(next.part, facts).id }
    case "fix":
      return { do: "fix", places: placesToFix(facts), countFirst: next.count_first, inFigure: view === "figure" }
    case "give_cut_out":
    case "correct_cut_out":
      return { do: "mark_subject", photo: next.photo }
    case "choose_another_draft":
      return { do: "choose_another_draft" }
    case "check_cut_out":
      return { do: "correct_cut_out", photo: photoWithoutFit(facts) }
    case "add_photo":
      return { do: "add_photo" }
    case "compare":
      return { do: "compare" }
    case "count_and_export":
      return { do: "go", step: "base" }
  }
}

/** The 3D model that becomes the figure. After an undo there may be models, but none of them in use. */
export const modelInUse = ({ models }: Pick<ProjectFacts, "models">) => models.find(({ in_use }) => in_use)

/** Which views have something to show, or will have it soon. */
export const viewsOf = (facts: Pick<ProjectFacts, "models" | "photos">): Record<View, boolean> => ({
  // Until there is a model, the photo is all there is.
  figure: !!modelInUse(facts) || facts.photos.length === 0,
  photo: facts.photos.length > 0,
  raw: !!modelInUse(facts),
})

/** Nothing is left that anybody should look at: no problem, no warning and no difference from a photo, not even a guess. */
export const isSpotless = (facts: ProjectFacts) =>
  facts.print_check?.problems.length === 0 && differencesOf(facts).length === 0

/** How many problems "fix" would repair. */
export const placesToFix = ({ print_check }: Pick<ProjectFacts, "print_check">) =>
  print_check?.problems.filter(({ repair }) => repair).length ?? 0

/** The first problem that goes away when the app sets this part by itself. */
const problemOf = (part: Part, { print_check }: ProjectFacts) =>
  print_check!.problems.find(({ repair }) => repair?.action === "fit" && repair.part === part)!

export const sureDifferences = (facts: ProjectFacts) =>
  differencesOf(facts).filter(({ difference }) => difference.is_sure)

const photoWithoutFit = (facts: ProjectFacts) =>
  photosOf(facts).find(({ verdict }) => verdict === "no_fit")?.photo ?? facts.photos[0].id
