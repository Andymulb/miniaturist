import type { Colour } from "@/engine"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"
import { isSame, paletteOf } from "./palette"
import { Swatches, type SwatchesProps } from "./swatches"
import { nameOf } from "./words"

/** The filaments to choose from, with the numbers of those in use. No print has more than four. */
export function Palette(props: Pick<SwatchesProps, "label" | "chosen" | "onChange" | "isMultiple" | "isRoomFor">) {
  const { facts, colours } = useBench()
  const t = useTexts()
  const palette = paletteOf({ ...facts, colours }).map((it) => ({ colour: it.colour, name: nameOf(it, t) }))
  const filaments = colours?.filaments ?? []
  const numberOf = (colour: Colour) => {
    const at = filaments.findIndex((it) => it.colour && isSame(it.colour.colour, colour))
    // A single one needs no number.
    return filaments.length > 1 && at >= 0 ? at + 1 : null
  }
  const isRoom = palette.every(({ colour }) => props.isRoomFor!(colour))
  return (
    <>
      <Swatches palette={palette} numberOf={numberOf} {...props} />
      {!isRoom && <p className="text-xs text-pretty text-muted-foreground">{t.colours.limit}</p>}
    </>
  )
}
