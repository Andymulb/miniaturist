import { cn } from "cn"

import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import type { Colour } from "@/engine"
import { useTexts } from "@/texts"
import { isDark, isSame } from "./palette"

/** A colour, and what the page calls it. */
export interface Swatch {
  colour: Colour
  name: string
}

export interface SwatchesProps {
  label: string
  palette: Swatch[]
  chosen: Colour[]
  onChange: (chosen: Colour[]) => void
  /** Any number of them can be chosen, else one or none. */
  isMultiple?: boolean
  /** The number of the filament that has a colour, if the print needs it. */
  numberOf?: (colour: Colour) => number | null
  /** Whether it can still be chosen. */
  isRoomFor?: (colour: Colour) => boolean
}

/**
 * Colours to choose from. The chosen ones have a ring, and those that the print needs have their number, so nobody has to
 * tell them by the colour alone. Where there is room, their names stand below them.
 */
export function Swatches({ label, palette, chosen, onChange, isMultiple, numberOf, isRoomFor }: SwatchesProps) {
  const { inUse } = useTexts().colours
  const isChosen = (colour: Colour) => chosen.some((it) => isSame(it, colour))
  return (
    <ToggleGroup
      aria-label={label}
      className="grid w-full grid-cols-4 tight:grid-cols-8 short:grid-cols-8"
      spacing={0}
      multiple={isMultiple}
      value={palette.map(({ colour }) => colour).filter(isChosen)}
      onValueChange={onChange}
    >
      {palette.map(({ colour, name }) => {
        const number = numberOf?.(colour)
        return (
          <Tooltip key={colour}>
            <TooltipTrigger
              render={
                <ToggleGroupItem
                  value={colour}
                  disabled={!isChosen(colour) && isRoomFor?.(colour) === false}
                  aria-label={number ? inUse(name, number) : name}
                  className="group/swatch h-14 w-full min-w-0 flex-col gap-1 rounded-md! px-0! tight:h-11 short:h-11 aria-pressed:bg-transparent"
                />
              }
            >
              <span
                aria-hidden
                style={{ backgroundColor: colour }}
                className={cn(
                  "grid size-7 place-items-center rounded-full border border-input text-xs ring-primary ring-offset-2 ring-offset-background group-aria-pressed/swatch:ring-2",
                  isDark(colour) ? "text-white" : "text-black",
                )}
              >
                {number}
              </span>
              <span aria-hidden className="text-2xs font-normal tight:hidden short:hidden">
                {name}
              </span>
            </TooltipTrigger>
            {/* Only where the name doesn't stand there already. */}
            <TooltipContent className="hidden tight:inline-flex short:inline-flex">{name}</TooltipContent>
          </Tooltip>
        )
      })}
    </ToggleGroup>
  )
}
