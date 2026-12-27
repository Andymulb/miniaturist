import { cn } from "cn"
import { PlusIcon } from "lucide-react"
import { useEffect, useRef, useState } from "react"

import { setFilaments } from "@/api"
import { buttonVariants } from "@/components/ui/button"
import type { Colour } from "@/engine"
import { useBench } from "@/project/bench"
import { Foot, StepBody } from "@/project/foot"
import { Ways } from "@/project/next-button"
import { useTexts } from "@/texts"
import { isSame, USUAL } from "./palette"
import { Swatches, type Swatch } from "./swatches"
import { nameOf } from "./words"

/** The question which filaments somebody has. The answer counts for all figures. */
export function OwnFilaments({ onDone }: { onDone: () => void }) {
  const { facts, fail, forgive, change } = useBench()
  const t = useTexts()
  const { own } = t.colours
  const [chosen, setChosen] = useState<Colour[]>(() => facts.own_filaments?.map(({ colour }) => colour) ?? [])
  const usual = USUAL.map((it): Swatch => ({ colour: it.colour, name: nameOf(it, t) }))
  const isUsual = (colour: Colour) => USUAL.some((it) => isSame(it.colour, colour))
  const [others, setOthers] = useState<Swatch[]>(() =>
    (facts.own_filaments ?? [])
      .filter(({ colour }) => !isUsual(colour))
      .map((it) => ({ colour: it.colour, name: nameOf(it, t) })),
  )
  const names = [...usual, ...others].filter(({ colour }) => chosen.some((it) => isSame(it, colour))).map(({ name }) => name)
  const add = (colour: Colour) => {
    const isNew = !isUsual(colour) && !others.some((it) => isSame(it.colour, colour))
    // The engine finds a name for it as soon as it knows it.
    if (isNew) setOthers([...others, { colour, name: colour.toUpperCase() }])
    setChosen([...chosen.filter((it) => !isSame(it, colour)), colour])
  }
  const save = async () => {
    forgive()
    const isSaved = await setFilaments(chosen).then(() => true, fail)
    if (!isSaved) return
    onDone()
    // The app has chosen from other ones. What a person chooses stays.
    if (facts.colours?.is_suggestion) void change("set_colours", { filaments: [] })
  }
  return (
    <>
      <StepBody className="space-y-3 pt-3">
        <h3 className="font-medium">{own.title}</h3>
        <Swatches label={own.title} palette={[...usual, ...others]} chosen={chosen} onChange={setChosen} isMultiple />
        {chosen.length > 0 && <p className="text-pretty">{names.join(", ")}</p>}
        <ColourField label={own.other} onChange={add} />
        <p className="text-xs text-pretty text-muted-foreground">{own.what}</p>
      </StepBody>
      <Foot>
        <Ways button={own.done} onClick={save} />
      </Foot>
    </>
  )
}

/** The browser's own field for a colour, which looks like a button. */
function ColourField({ label, onChange }: { label: string; onChange: (colour: Colour) => void }) {
  const field = useRef<HTMLInputElement>(null)
  const latest = useRef(onChange)
  latest.current = onChange
  useEffect(() => {
    // React's own "onChange" already hears every colour on the way to the one that somebody takes.
    const { current: input } = field
    const take = () => latest.current(input!.value)
    input!.addEventListener("change", take)
    return () => input!.removeEventListener("change", take)
  }, [])
  return (
    <label
      className={cn(buttonVariants({ variant: "outline" }), "relative focus-within:ring-3 focus-within:ring-ring")}
    >
      <PlusIcon aria-hidden /> {label}
      <input
        ref={field}
        type="color"
        defaultValue="#808080"
        className="absolute inset-0 size-full cursor-pointer opacity-0"
      />
    </label>
  )
}
