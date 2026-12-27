import type { DifferenceFact, PhotoInUse, ProjectFacts } from "@/engine"
import type { Tone } from "@/parts/sign"
import type { Texts } from "@/texts"
import { differencesIn, hasCutOut, isOtherSideUp, seenIn } from "./match"

export interface DifferenceWords {
  title: string
  /** What stands at its ring, where there is less room. */
  ring: string
}

export function differenceWords({ kind, size_mm, is_sure }: DifferenceFact, t: Texts): DifferenceWords {
  const { photo } = t
  const size = t.mm(size_mm)
  const isMissing = kind === "missing"
  const measured = isMissing ? photo.isMissing(size) : photo.isTooMuch(size)
  if (is_sure) return { title: measured, ring: measured }
  return { title: isMissing ? photo.maybeMissing(size) : photo.maybeTooMuch(size), ring: `${measured}?` }
}

/** What a photo as a whole says about the figure. */
export interface PhotoState {
  tone: Tone
  title: string
  /** Why there is no answer, and what helps. */
  why?: string
}

export function photoState(photo: PhotoInUse, facts: ProjectFacts, t: Texts): PhotoState {
  const seen = seenIn(facts, photo.id)
  const { photo: words } = t
  if (!hasCutOut(photo)) return { tone: "unknown", title: words.noSubject, why: words.noSubjectWhy }
  const failed = facts.photo_match && "failed" in facts.photo_match ? facts.photo_match.photo : null
  if (failed === photo.id) return { tone: "unknown", title: words.failed, why: words.noSubjectWhy }
  if (!seen) return { tone: "unknown", title: t.repair.notChecked, why: words.notComparedWhy }
  if (seen.verdict === "no_fit") return { tone: "guess", title: words.noFit, why: words.noFitWhy }
  if (seen.verdict === "several_places") {
    return { tone: "guess", title: words.severalPlaces, why: words.severalWhy }
  }
  if (isOtherSideUp(seen, facts)) {
    return { tone: "guess", title: words.otherSideUp, why: words.otherSideUpWhy }
  }
  const [largest] = differencesIn(facts, photo.id)
  if (!largest) {
    return { tone: "passed", title: words.noDifference(t.mm(seen.measurement_error_mm)) }
  }
  const { title } = differenceWords(largest, t)
  return { tone: largest.is_sure ? "problem" : "guess", title }
}
