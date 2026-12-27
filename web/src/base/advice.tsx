import { useRef } from "react"

import { Button } from "@/components/ui/button"
import { Sign } from "@/parts/sign"
import { turnToFront } from "@/photo/match"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"

/** What the engine has noticed about how the figure stands. If it falls over, the filled button says so. */
export function Advice() {
  const { facts: now, working, change, showResult } = useBench()
  const t = useTexts()
  // While the next figure is made, nothing should jump away under the mouse.
  const last = useRef(now)
  if (now.figure) last.current = now
  const facts = working ? last.current : now
  const turn = turnToFront(facts)
  return (
    <>
      {turn && facts.recipe.base.shape !== "none" && (
        <Point
          words={t.base.otherSide}
          help={t.photo.turnToFront}
          onHelp={() => change("change_settings", { turn: turn.turn }).then(showResult)}
        />
      )}
    </>
  )
}

interface PointProps {
  words: string
  /** The words of a button. */
  help: string
  onHelp: () => unknown
}

function Point({ words, help, onHelp }: PointProps) {
  const { working } = useBench()
  return (
    <div className="flex gap-2">
      <Sign tone="warning" />
      <div className="space-y-2">
        <p className="text-pretty">{words}</p>
        <Button variant="outline" disabled={!!working} onClick={onHelp}>
          {help}
        </Button>
      </div>
    </div>
  )
}
