import { ArrowLeftIcon } from "lucide-react"
import { useEffect, useRef } from "react"

import { Button } from "@/components/ui/button"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import type { Colour } from "@/engine"
import { Slide } from "@/parts/slide"
import { useBench } from "@/project/bench"
import { Foot, StepBody } from "@/project/foot"
import { useTexts } from "@/texts"
import { Palette } from "./filaments"
import { isRoomFor } from "./palette"
import { colourAt, type Spot } from "./spot"

/** Gives the place that somebody has tapped another colour. The figure shows what gets it until then. */
export function SpotPanel({ spot }: { spot: Spot }) {
  const { facts, spots, change } = useBench()
  const { spot: words } = useTexts().colours
  const { openSpot, adjustSpot } = spots
  const { at, isWhole, sizeMm, dot } = spot
  const isFull = !!facts.colours?.full
  const back = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    // What led here from the keyboard is gone.
    if (document.activeElement === document.body) back.current?.focus()
  }, [])
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      const isElsewhere = event.target instanceof Element && event.target.closest("input, [role=dialog], [role=menu]")
      if (event.key === "Escape" && !event.defaultPrevented && !isElsewhere) openSpot(null)
    }
    window.addEventListener("keydown", press)
    return () => window.removeEventListener("keydown", press)
  }, [openSpot])

  const give = async (colour: Colour, size = sizeMm) => {
    adjustSpot({ isOpen: false })
    const input = { at, colour, size_mm: isWhole ? undefined : size }
    // Null is a refusal: the place still waits for a colour.
    if ((await change("set_colours", input)) === null) adjustSpot({ isOpen: true })
  }
  const resize = (size: number) => {
    adjustSpot({ sizeMm: size, isOpen: !dot })
    if (dot) void give(dot.colour.colour, size)
  }
  const chosen = colourAt(spot, facts)
  return (
    <>
      <StepBody className="space-y-2">
        <div className="-ml-2 flex items-center gap-1.5">
          <Button
            ref={back}
            variant="ghost"
            size="icon-sm"
            title={words.back}
            aria-label={words.back}
            onClick={() => openSpot(null)}
          >
            <ArrowLeftIcon />
          </Button>
          <h3 className="font-medium">{isWhole ? words.area : words.place}</h3>
        </div>
        {!isFull && (
          <ToggleGroup
            aria-label={words.what}
            className="grid w-full auto-cols-fr grid-flow-col rounded-lg p-0.5 ring-1 ring-border"
            spacing={0.5}
            size="sm"
            value={isWhole === null ? [] : [isWhole ? "whole" : "here"]}
            onValueChange={([next]) => next && adjustSpot({ isWhole: next === "whole", isOpen: true })}
          >
            <ToggleGroupItem value="whole" className="aria-pressed:bg-accent">
              {words.whole}
            </ToggleGroupItem>
            <ToggleGroupItem value="here" className="aria-pressed:bg-accent">
              {words.here}
            </ToggleGroupItem>
          </ToggleGroup>
        )}
        {isWhole === false && (
          <Slide
            label={words.size}
            unit="mm"
            value={sizeMm}
            min={1}
            max={30}
            step={0.5}
            onSlide={(size) => adjustSpot({ sizeMm: size, isOpen: true })}
            onSettle={() => resize(sizeMm)}
            onCancel={() => adjustSpot({ sizeMm: dot?.size_mm ?? sizeMm })}
            onType={resize}
          />
        )}
        <Palette
          label={isWhole ? words.area : words.place}
          chosen={chosen ? [chosen] : []}
          isRoomFor={(colour) => isRoomFor(colour, "place", facts, { but: dot })}
          onChange={([colour]) => colour && isWhole !== null && void give(colour)}
        />
      </StepBody>
      <Foot />
    </>
  )
}
