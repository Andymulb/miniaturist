import type { PhotoAnswer, ProjectFacts } from "@/engine"
import type { Tone } from "@/parts/sign"
import { differencesOf, photosOf } from "@/photo/match"
import { problemWords } from "@/repair/words"
import type { Texts } from "@/texts"

/** The answer to one of the two questions of the app. */
export interface InWords {
  tone: Tone
  /** The answer itself. */
  words: string
  /** What it leaves open. */
  more?: string
}

/** Whether the figure can be printed. Passed with warnings isn't the same as passed. */
export function printAnswer({ print_check }: ProjectFacts, isWorking: boolean, t: Texts): InWords {
  if (!print_check) return { tone: "unknown", words: isWorking ? t.repair.checking : t.repair.notChecked }
  const { passed, problems, warnings, thinnest_leg } = print_check
  const more = [
    !passed && warnings > 0 && t.repair.warnings(warnings),
    thinnest_leg && t.repair.thinnestLeg(t.mm(thinnest_leg.diameter_mm)),
  ]
  return {
    tone: !passed ? "problem" : warnings > 0 ? "warning" : "passed",
    words: !passed
      ? t.repair.notPassed(problems.length - warnings)
      : warnings > 0
        ? t.start.passedWith(warnings)
        : t.repair.passed,
    more: more.filter(Boolean).join(". "),
  }
}

/** The same in sentences, with the number of warnings, and with a warning that the figure falls over. */
export function printWords(facts: ProjectFacts, t: Texts): string {
  const { words } = printAnswer(facts, false, t)
  const { passed = true, warnings = 0, problems = [] } = facts.print_check ?? {}
  const falls = problems.filter(({ problem }) => problem === "topples").map((problem) => problemWords(problem, t).title)
  return [words, ...(!passed && warnings > 0 ? [t.repair.warnings(warnings)] : []), ...falls]
    .map((it) => `${it}.`)
    .join(" ")
}

/** Whether the figure matches the photos. */
export function photoAnswer(facts: ProjectFacts, isWorking: boolean, t: Texts): InWords {
  const { photo_answer: answer, photo_match } = facts
  const { photo } = t
  const isDeep = !!photo_match && "photos" in photo_match && photo_match.depth_checked
  const more = isDeep ? photo.depth : photo.noDepth
  if (answer.answer === "not_compared" && isWorking) return { tone: "unknown", words: photo.comparing }
  const words = photoWords(answer, facts, t)
  switch (answer.answer) {
    case "matches":
      return { tone: answer.may_differ || answer.unclear > 0 ? "guess" : "passed", words, more }
    case "differs":
      return { tone: "problem", words, more }
    case "unclear":
    case "other_side_up":
      return { tone: "guess", words }
    case "no_photo":
      return { tone: "unknown", words, more: photo.addOne }
    default:
      return { tone: "unknown", words }
  }
}

function photoWords(answer: PhotoAnswer, facts: ProjectFacts, t: Texts): string {
  const { photo } = t
  switch (answer.answer) {
    case "matches": {
      const within = t.mm(answer.within_mm)
      if (answer.may_differ) return photo.butUnsure(within, differencesOf(facts).length)
      return answer.unclear > 0 ? photo.butUnclear(within, answer.unclear) : photo.matches(within)
    }
    case "differs":
      return answer.kind === "missing" ? photo.missing(t.mm(answer.size_mm)) : photo.extra(t.mm(answer.size_mm))
    case "unclear":
      return photosOf(facts).some(({ verdict }) => verdict === "no_fit") ? photo.noFit : photo.severalPlaces
    case "other_side_up":
      return photo.otherSideUp
    case "no_photo":
      return photo.noPhoto
    case "no_subject":
      return photo.noSubject
    case "failed":
      return photo.failed
    case "not_compared":
      return t.repair.notChecked
  }
}
