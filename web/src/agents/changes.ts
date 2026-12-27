import type { Changed, Export, HistoryEntry, ProjectFacts } from "@/engine"
import type { Place } from "@/stage"

/** The time of an entry in the history or of an export. */
const timeOf = ({ time }: { time: string }) => Date.parse(time)

function latest({ history, exports }: Pick<ProjectFacts, "history" | "exports">): HistoryEntry | Export | undefined {
  const change = history.findLast(({ undone }) => !undone)
  const written = exports.at(-1)
  if (!change || !written) return change ?? written
  return timeOf(written) >= timeOf(change) ? written : change
}

/** Everything until then has been seen. */
export const seenSoFar = (facts: Pick<ProjectFacts, "history" | "exports">) => {
  const last = latest(facts)
  return last ? timeOf(last) : 0
}

/** The latest that an agent did, if the person hasn't seen it and hasn't done anything since. */
export function newsOf(facts: Pick<ProjectFacts, "history" | "exports">, seen: number) {
  const last = latest(facts)
  return last?.by.kind === "agent" && timeOf(last) > seen ? last : null
}

/** Where a change can be seen: in a photo, or at places on the figure. Without either, on the whole figure. */
export function whereIs(changed: Changed): { photo?: string; places: Place[] } {
  const photo = changed.cut_outs?.at(-1)?.photo ?? changed.photos_added?.at(-1)
  const repairs = [...(changed.repairs_added ?? []), ...(changed.repairs_taken_back ?? [])]
  const places = repairs.flatMap((repair) => ("at" in repair && repair.at ? [repair.at] : []))
  const coloured = changed.colours?.place?.at
  return { photo: changed.model ? undefined : photo, places: coloured ? [...places, coloured] : places }
}
