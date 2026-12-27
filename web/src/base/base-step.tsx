import { useEffect } from "react"

import { whatIf } from "@/api"
import { Button } from "@/components/ui/button"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import type { Part } from "@/engine"
import { useLive } from "@/live"
import { Sign } from "@/parts/sign"
import { useBench, type InputOf } from "@/project/bench"
import { Foot, StepBody } from "@/project/foot"
import { useTexts } from "@/texts"
import { BasePart } from "./base-part"
import { partOf } from "./faults"
import { NamePart } from "./name-part"
import { StandPart } from "./stand-part"
import { useStanding } from "./standing"

const PARTS = { stand: StandPart, base: BasePart, name: NamePart }

/** Step 3: how the figure stands, its base, and the name on it. What is open can be moved on the figure, too. */
export function BaseStep() {
  const { part } = useBench()
  const Open = PARTS[part]
  useLoadedFigure()
  return (
    <>
      <div className="shrink-0 px-4 pt-3 pb-1 short:pt-2 short:pb-0">
        <PartSwitch />
      </div>
      <StepBody key={part} className="space-y-4 pt-3">
        <Open />
      </StepBody>
      <Foot help={<Help />} />
    </>
  )
}

/** After a start of the engine, its first answer takes seconds. So it hears a question before a hand moves anything. */
function useLoadedFigure() {
  const { facts } = useBench()
  const { project, figure, recipe } = facts
  const { state } = useLive()
  useEffect(() => {
    if (!figure || state !== "on") return
    whatIf(project, { operation: "set_base", input: { sink_mm: recipe.base.sink_mm } }).catch(() => {})
  }, [project, !figure, state])
}

function PartSwitch() {
  const { part, openPart } = useBench()
  const { base } = useTexts()
  const { problems } = useStanding()
  return (
    <ToggleGroup
      aria-label={base.what}
      className="grid w-full grid-cols-3 rounded-lg p-0.5 ring-1 ring-border"
      spacing={0.5}
      size="sm"
      value={[part]}
      // A second click on the open one brings the view back.
      onValueChange={([next]) => openPart((next as Part) ?? part)}
    >
      {(Object.keys(PARTS) as Part[]).map((id) => {
        const faults = problems.filter((problem) => partOf(problem) === id).length
        return (
          <ToggleGroupItem
            key={id}
            value={id}
            aria-label={faults > 0 ? base.withProblems(base.parts[id], faults) : undefined}
            className="aria-pressed:bg-accent"
          >
            {base.parts[id]}
            {faults > 0 && <Sign tone="problem" className="mt-0" />}
          </ToggleGroupItem>
        )
      })}
    </ToggleGroup>
  )
}

/** What puts a refused change right. */
function Help() {
  const { facts, refused, change } = useBench()
  const { base, common } = useTexts()
  if (refused?.operation !== "set_base" && refused?.operation !== "change_settings") return null
  const { height_mm, margin_mm, font: now } = facts.recipe.base
  // The base that no foot stands on is there already, and the figure can't be made any more.
  if (refused.why.refusal === "off_base" && !facts.figure) {
    return (
      <Button
        variant="outline"
        className="mt-2 flex"
        onClick={() => change("set_base", { automatic: ["base"], height_mm, margin_mm })}
      >
        {common.next.fit.base}
      </Button>
    )
  }
  // The letters lack one of the name, but others have it.
  const font = refused.why.refusal === "letter_missing" && refused.why.other_font
  if (!font || font === now) return null
  return (
    <Button
      variant="outline"
      className="mt-2 flex"
      onClick={() => change("set_base", { ...(refused.input as InputOf<"set_base">), font })}
    >
      {base.writeIn(base.fonts[font])}
    </Button>
  )
}
