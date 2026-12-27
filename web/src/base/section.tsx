import { RotateCcwIcon, SparklesIcon } from "lucide-react"
import type { ReactNode } from "react"

import { Button } from "@/components/ui/button"
import { Collapsible, CollapsibleContent } from "@/components/ui/collapsible"
import type { FindingKind, Part } from "@/engine"
import { FoldTitle } from "@/parts/fold"
import { Sign, type Tone } from "@/parts/sign"
import { useBench } from "@/project/bench"
import { useNext } from "@/project/next-button"
import { problemWords } from "@/repair/words"
import { useTexts } from "@/texts"
import { partOf } from "./faults"
import { useStanding } from "./standing"

/** What is wrong with a part, each with the button that puts it right. */
export function Faults({ part }: { part: Part }) {
  const { problems, isUnknown, isOff } = useStanding()
  const { failures } = useTexts()
  if (isOff && part !== "name") return <Line tone="problem" title={failures.off_base} />
  if (isUnknown) return null
  // A foot without a base under it doesn't stand either.
  const isMine = (problem: FindingKind) =>
    partOf(problem) === part || (part === "stand" && problem.problem === "beside_base")
  return problems.filter(isMine).map((it) => <Fault key={it.problem} fault={it} />)
}

function Fault({ fault }: { fault: FindingKind }) {
  const { facts, trial, working, change, showResult } = useBench()
  const t = useTexts()
  const { action } = useNext()
  const { title, more } = problemWords(fault, t, facts.recipe.base.shape !== "none")
  const found = facts.print_check?.problems.find(({ problem }) => problem === fault.problem)
  const cure = !trial && found?.repair?.action === "fit" ? found.repair.part : null
  // The filled button says the same already.
  const isSaid = action.do === "fit" && action.problem === found?.id
  return (
    <Line tone={found?.severity === "warning" ? "warning" : "problem"} title={`${title}.`}>
      {more && <p className="text-xs text-muted-foreground">{more}.</p>}
      {cure && !isSaid && (
        <Button
          variant="outline"
          className="mt-2"
          disabled={!!working}
          onClick={async () => {
            const result = await change("repair", {
              action: "fix",
              problem: found!.id,
              figure: facts.figure ?? undefined,
            })
            if (cure === "name") showResult(result)
          }}
        >
          {t.common.next.fit[cure]}
        </Button>
      )}
    </Line>
  )
}

/** A sentence about the figure with its sign, and what belongs to it. */
export const Line = ({ tone, title, children }: { tone: Tone; title: string; children?: ReactNode }) => (
  <div className="flex gap-2">
    <Sign tone={tone} />
    <div className="min-w-0 text-pretty">
      <p className="font-medium">{title}</p>
      {children}
    </div>
  </div>
)

/** Numbers, who has set them, and the way back to what the app chooses. */
export function Numbers({ part, title, children }: { part: Part; title: string; children: ReactNode }) {
  const { working, change, showResult } = useBench()
  const { base } = useTexts()
  return (
    <section>
      <div className="mb-1 flex h-8 items-center justify-between gap-2 touch:h-11">
        <h3 className="font-medium">{title}</h3>
        {useIsByHand(part) ? (
          <Button
            variant="ghost"
            size="sm"
            className="-mr-2.5"
            disabled={!!working}
            onClick={async () => {
              const result = await change("set_base", { automatic: [part] })
              if (part === "name") showResult(result)
            }}
          >
            <RotateCcwIcon />
            {base.backToAutomatic}
          </Button>
        ) : (
          <span className="flex items-center gap-1.5 text-xs text-muted-foreground">
            <SparklesIcon aria-hidden className="size-3.5" />
            {base.automatic}
          </span>
        )}
      </div>
      {children}
    </section>
  )
}

export const useIsByHand = (part: Part) => !!useStanding().standing?.by_hand.includes(part)

/** Short fields side by side. */
export const Row = ({ children }: { children: ReactNode }) => (
  <div className="flex gap-2 *:min-w-0 *:flex-1 [&_[data-slot=field-label]]:truncate [&_[data-slot=field-label]]:font-normal">
    {children}
  </div>
)

/** Numbers for what a hand does on the figure. */
export function ExactPlace({ children }: { children: ReactNode }) {
  const { base } = useTexts()
  return (
    <Collapsible>
      <FoldTitle>{base.exact}</FoldTitle>
      <CollapsibleContent className="pt-2">
        <Row>{children}</Row>
      </CollapsibleContent>
    </Collapsible>
  )
}
