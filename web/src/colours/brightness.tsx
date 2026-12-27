import { useState } from "react"

import { Slide } from "@/parts/slide"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"

/** How bright a figure in full colour is. At 100 %, colours from the photo are as light as there, if the app found its side. */
export function Brightness() {
  const { facts, change } = useBench()
  const { colours } = useTexts()
  const chosen = 100 * (facts.chosen_colours.brightness ?? 1)
  /** What the hand is choosing. */
  const [wanted, setWanted] = useState<number | null>(null)
  const value = Math.round(wanted ?? chosen)
  const take = async (percent: number) => {
    setWanted(percent)
    if (percent !== Math.round(chosen)) await change("set_colours", { brightness: percent / 100 })
    setWanted(null)
  }
  return (
    <Slide
      label={colours.brightness}
      unit="%"
      value={value}
      min={70}
      max={300}
      step={5}
      onSlide={setWanted}
      onSettle={() => void take(value)}
      onCancel={() => setWanted(null)}
      onType={take}
    />
  )
}
