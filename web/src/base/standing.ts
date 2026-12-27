import { useRef } from "react"

import type { FindingKind, StandingFact } from "@/engine"
import { useBench } from "@/project/bench"

interface Standing {
  standing: StandingFact | null
  problems: FindingKind[]
  /** A hand is moving something, and the engine hasn't said yet what is wrong with that. The rest is as it was before. */
  isUnknown: boolean
  /** The hand has pulled the base away from all feet. */
  isOff: boolean
}

/** How the figure stands in numbers, and what is wrong with that: while a hand is moving something, as it would be then. */
export function useStanding(): Standing {
  const { facts, trial } = useBench()
  // While the next figure is made, nothing should jump away under the mouse.
  const last = useRef(facts)
  if (facts.standing) last.current = facts
  const { standing, print_check } = last.current
  return {
    standing: trial?.standing ?? standing,
    problems: trial?.problems ?? print_check?.problems ?? [],
    isUnknown: !!trial && !trial.problems,
    isOff: trial?.refusal?.refusal === "off_base",
  }
}
