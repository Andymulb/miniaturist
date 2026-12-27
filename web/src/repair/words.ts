import type { FindingKind, NoteFact, PrintCheck, Problem, ProjectFacts, Severity } from "@/engine"
import { whoIs } from "@/history/words"
import type { Texts } from "@/texts"
import { lastRepair, suggestionOf, type Done, type Plan } from "./plan"

export interface ProblemWords {
  title: string
  /** What it means, in a second line. */
  more: string
  /** What stands at its ring, where nobody sees the title. */
  ring: string
}

/** A problem in words. The first number of a leg is its thickness, that of a thin part its length, so both say which. */
export function problemWords(problem: FindingKind & { severity?: Severity }, t: Texts, isOnBase = true): ProblemWords {
  const { repair } = t
  const breaks = problem.severity === "fails"
  switch (problem.problem) {
    case "foot_hangs": {
      const gap = t.mm(problem.gap_mm)
      return { title: repair.footHangs(problem.feet, gap, isOnBase), more: "", ring: gap }
    }
    case "not_on_feet":
      return { title: repair.notOnFeet, more: repair.notOnFeetHelp, ring: "" }
    case "beside_base": {
      const over = t.mm(problem.over_mm)
      return { title: repair.besideBase(problem.feet, over), more: "", ring: repair.over(over) }
    }
    case "name_over_edge": {
      const over = t.mm(problem.over_mm)
      return { title: repair.nameOver(over), more: repair.nameOverWhy, ring: repair.over(over) }
    }
    case "name_covered":
      return { title: repair.nameCovered, more: "", ring: repair.underFigure }
    case "thin_leg": {
      const [thick, wanted] = [t.mm(problem.diameter_mm), t.mm(problem.wanted_mm)]
      // Rounded, both can be the same.
      const title = thick === wanted ? repair.legJustUnder(wanted) : repair.leg(thick)
      return { title, more: breaks ? repair.willBreak : repair.safer(wanted), ring: repair.thick(thick) }
    }
    case "thin_part": {
      const [length, wanted] = [t.mm(problem.length_mm), t.mm(problem.wanted_mm)]
      const more = breaks ? repair.tooThin(wanted) : repair.thinnerThan(wanted)
      return { title: repair.thinPart(length), more, ring: repair.long(length) }
    }
    case "topples": {
      const title = problem.degrees > 0 ? repair.topples(t.degrees(problem.degrees)) : repair.topplesNow
      return { title, more: repair.topplesWhy, ring: repair.fallsOver }
    }
    case "hidden_cavity":
      return { title: repair.cavity(t.volume(problem.volume_mm3)), more: repair.cavityWhy, ring: repair.hollow }
  }
}

/** Problems of the same kind that are equally bad, in the order of the check. */
export function kindsOf(problems: Problem[]): Problem[][] {
  const kinds = new Map<string, Problem[]>()
  for (const problem of problems) {
    const kind = `${problem.problem} ${problem.severity}`
    kinds.set(kind, [...(kinds.get(kind) ?? []), problem])
  }
  return [...kinds.values()]
}

/** Several problems of one kind in words. */
export function kindWords(problems: Problem[], t: Texts, isOnBase = true): Pick<ProblemWords, "title" | "more"> {
  const { repair } = t
  const [first] = problems
  const { title, more } = problemWords(first, t, isOnBase)
  switch (first.problem) {
    case "thin_leg": {
      const legs = problems.flatMap((problem) => ("diameter_mm" in problem ? [problem.diameter_mm] : []))
      const [from, to, wanted] = [Math.min(...legs), Math.max(...legs), first.wanted_mm]
      // As in `problemWords`: rounded, a leg can seem as thick as it should be.
      const most = t.mm(to) === t.mm(wanted) ? repair.justUnder(t.mm(wanted)) : t.mm(to)
      const thick = t.mm(from) === t.mm(to) ? most : repair.range(t.number(from), most)
      return { title: repair.legs(legs.length, thick), more }
    }
    case "thin_part":
      return { title: repair.thinParts(problems.length), more }
    case "hidden_cavity":
      return { title: repair.cavities(problems.length), more }
    default:
      // The check tells these only once for a figure.
      return { title, more }
  }
}

/** How far the numbers of a list can be trusted. */
export function ruleWords({ accuracy_mm, problems }: PrintCheck, t: Texts): string {
  const wanted = problems.flatMap((problem) => ("wanted_mm" in problem ? [problem.wanted_mm] : []))
  const [leg, part] = [...new Set(wanted)].toSorted((a, b) => b - a).map(t.mm)
  const measured = t.repair.measured(t.mm(accuracy_mm))
  if (!leg) return measured
  return `${measured} ${part ? t.repair.rules(leg, part) : t.repair.rule(leg)}`
}

/** What happened on the way to the figure. */
export function noteWords(note: NoteFact, { recipe, standing }: ProjectFacts, t: Texts): string {
  const { notes, tools } = t.repair
  switch (note.note) {
    case "loose_parts":
      return notes.looseParts(note.count, t.mm(note.length_mm))
    case "levelled":
      return standing?.feet.some(({ state }) => state === "stands")
        ? notes.onFeet(t.degrees(note.degrees))
        : notes.levelled(t.degrees(note.degrees))
    case "legs_fitted":
      return notes.legsFitted(note.longer_mm && t.mm(note.longer_mm), note.shorter_mm && t.mm(note.shorter_mm))
    case "not_levelled":
      return notes.notLevelled(t.degrees(note.degrees))
    case "made_up":
      return notes.madeUp(t.percent(note.share))
    case "filled_cavities":
      return notes.filled(t.volume(note.volume_mm3))
    case "joined_strands":
      return notes.strands
    case "raised_foot":
      return notes.raisedFoot(t.mm(note.above_mm), recipe.base.shape !== "none")
    case "took_off":
      return notes.tookOff(t.mm(note.length_mm))
    case "repair_without_effect":
      return notes.noEffect(tools[recipe.repairs[note.repair - 1].action])
  }
}

/** What the last repair did, and who did it if that was an agent. Null if the last change was something else. */
export function lastRepairWords(facts: ProjectFacts, t: Texts): string | null {
  const last = lastRepair(facts)
  if (!last) return null
  const words = doneWords(last.done, t)
  return last.by.kind === "agent" ? t.repair.done.by(whoIs(last.by, t), words) : words
}

function doneWords(it: Done, t: Texts): string {
  const { done } = t.repair
  switch (it.did) {
    case "strengthen":
      return done.strengthen(t.mm(it.below_mm))
    case "thicken":
      if (it.by_mm === null) return done.thickenHere
      return it.by_mm < 0.05 ? done.notThicker : done.thicken(t.mm(it.by_mm))
    case "cut-flat":
      return done["cut-flat"](t.mm(it.by_mm))
    case "remove":
      return it.length_mm === null ? done.removed : done.remove(t.mm(it.length_mm))
    case "several":
      return done.several(it.places)
    default:
      return done[it.did]
  }
}

/** The button that carries out a plan. */
export function planWords(plan: Plan, t: Texts): string {
  const { tool, amount, cut } = plan
  const { doIt } = t.repair
  if (suggestionOf(plan)?.hasUnknownAmount) return doIt.strengthen
  if (tool === "thicken") return doIt.thicken(t.mm(amount))
  return tool === "cut-flat" ? doIt["cut-flat"](t.mm(cut)) : doIt[tool]
}

/** What the tool of a plan does. */
export function toolWords(plan: Plan, t: Texts): string {
  const below = suggestionOf(plan)?.below
  return below ? t.repair.onlyThin(t.mm(below)) : t.repair.toolWhat[plan.tool]
}
