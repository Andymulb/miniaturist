import type { FindingKind, Part, ProjectFacts } from "@/engine"

/** Where step 3 has something against a problem. */
const PARTS: Partial<Record<FindingKind["problem"], Part>> = {
  foot_hangs: "stand",
  not_on_feet: "stand",
  beside_base: "base",
  topples: "base",
  name_over_edge: "name",
  name_covered: "name",
}
export const partOf = ({ problem }: FindingKind): Part | undefined => PARTS[problem]

/** The first problem that step 3 can do something against. */
export const firstFault = ({ print_check }: Pick<ProjectFacts, "print_check">) => print_check?.problems.find(partOf)

/** The part that somebody should look at first. */
export function partInNeed(facts: Pick<ProjectFacts, "print_check">): Part | undefined {
  const fault = firstFault(facts)
  return fault && partOf(fault)
}
