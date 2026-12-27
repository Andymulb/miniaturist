import { useEffect, useRef } from "react"

import { PhotoList } from "@/photo/photo-list"
import { hasFailed, useBench } from "@/project/bench"
import { Foot, StepBody } from "@/project/foot"
import { useTexts } from "@/texts"
import { PlacePanel } from "./place-panel"
import { PrintList } from "./print-list"

/**
 * Step 2: what the check has found, or what the photos say while one of them is shown. As soon as a place on the figure is
 * chosen, the tools for it.
 */
export function RepairStep() {
  const { facts, view, plan, chosen, refused } = useBench()
  const { repair } = useTexts()
  /** Where the list goes on for somebody who works with the keyboard. */
  const last = useRef<string>(undefined)
  useEffect(() => {
    if (chosen && "problem" in chosen) last.current = chosen.problem
  }, [chosen])
  if (plan) return <PlacePanel plan={plan} />
  return (
    <>
      <StepBody className="px-2">
        {view === "photo" ? (
          <PhotoList />
        ) : facts.print_check ? (
          <PrintList facts={facts} check={facts.print_check} last={last.current} />
        ) : (
          !hasFailed(refused) && <p className="px-2 text-muted-foreground">{repair.listComes}</p>
        )}
      </StepBody>
      <Foot />
    </>
  )
}
