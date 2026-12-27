import { Failed, Unreachable } from "@/api"
import type { Failure, Operations } from "@/engine"
import type { Texts } from "@/texts"

/** An operation that the engine refused, with what it was asked. Or the engine went away before it answered. */
export interface Refused {
  why: Failure | { refusal: "cut_off" }
  /** The engine's own sentence, in English. */
  message: string
  operation?: keyof Operations
  input?: unknown
}

export const refusedBy = (error: unknown, operation?: keyof Operations, input?: unknown): Refused =>
  error instanceof Failed
    ? { why: error.why, message: error.message, operation, input }
    : { why: { refusal: error instanceof Unreachable ? "cut_off" : "other" }, message: String(error), operation, input }

/** Limits with one decimal place that are possible themselves: up to 1.25 mm becomes "1.2 mm", not "1.3 mm". */
// Without "|| 0", a limit of 0 would read "-0".
const atLeast = (limit: number) => Math.ceil(limit * 10 - 1e-6) / 10 || 0
const atMost = (limit: number) => Math.floor(limit * 10 + 1e-6) / 10

/** Why it didn't work and what to do, in the language of the page. */
export function failureWords({ why, message, operation, input }: Refused, t: Texts): string {
  const { failures } = t
  switch (why.refusal) {
    case "no_effect": {
      const { action } = (input ?? {}) as { action?: string }
      const known: Record<string, string> = failures.noEffect
      return (action && known[action]) || failures.noEffect.other
    }
    case "out_of_range": {
      const units: Record<string, (value: number) => string> = { turn: t.degrees, brightness: t.percent }
      const say = why.name.endsWith("_mm") ? t.mm : (units[why.name] ?? t.number)
      // The base has a height, too.
      const isBase = operation === "set_base" && why.name === "height_mm"
      const what = isBase ? t.base.thickness : (failures.ranges[why.name] ?? failures.value)
      return failures.outOfRange(what, say(atLeast(why.from)), say(atMost(why.to)))
    }
    case "letter_missing":
      return (why.other_font ? failures.letterMissing : failures.letterNowhere)(why.letter)
    case "too_long":
      return failures.tooLong(t.mm(why.length_mm), t.mm(atMost(why.highest_mm)))
    case "no_space":
      return failures.noSpace(t.gigabytes(why.needed_bytes), t.gigabytes(why.free_bytes))
    case "unreadable":
      return failures.damagedFile(why.file.replace(/^.*\//, ""))
    case "other":
      return failures.other(message)
    default:
      return failures[why.refusal]
  }
}
