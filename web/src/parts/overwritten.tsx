import { FieldDescription } from "@/components/ui/field"
import { whoIs } from "@/history/words"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"

/** Tells somebody who is typing that an agent has changed the same thing meanwhile. `value` is how it is now. */
export function Overwritten({ value }: { value: string }) {
  const { facts } = useBench()
  const t = useTexts()
  const by = facts.history.findLast(({ undone }) => !undone)?.by
  const { overwritten, overwrittenSomehow } = t.agents
  return (
    <FieldDescription role="status" className="basis-full text-xs">
      {by?.kind === "agent" ? overwritten(whoIs(by, t), value) : overwrittenSomehow(value)}
    </FieldDescription>
  )
}
