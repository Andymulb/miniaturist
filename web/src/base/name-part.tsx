import { useId } from "react"

import { Button } from "@/components/ui/button"
import { Field, FieldTitle } from "@/components/ui/field"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { NumberField } from "@/parts/number-field"
import { useBench, type InputOf } from "@/project/bench"
import { useTexts } from "@/texts"
import { Advice } from "./advice"
import { Letters } from "./choices"
import { NameField } from "./name-field"
import { nameAt } from "./pull"
import { ExactPlace, Faults, Numbers, Row, useIsByHand } from "./section"
import { useStanding } from "./standing"

/** The name on the base: its text and letters, how large it is and where it stands. */
export function NamePart() {
  const { facts, change, showResult } = useBench()
  const { base: words } = useTexts()
  const { standing } = useStanding()
  const isQuiet = !useIsByHand("name")
  const { shape, font } = facts.recipe.base
  const set = (input: InputOf<"set_base">) => change("set_base", input)
  if (shape === "none") {
    return (
      <div className="space-y-3">
        <p>{words.needsBase}</p>
        <Button variant="outline" onClick={() => set({ shape: "oval" })}>
          {words.giveBase}
        </Button>
      </div>
    )
  }
  const { name } = standing ?? {}
  const field = (
    label: string,
    value: number,
    onChange: (value: number) => unknown,
    { unit = "mm", aloud, isSigned }: { unit?: string; aloud?: string; isSigned?: boolean } = {},
  ) => (
    <NumberField
      label={label}
      name={aloud}
      unit={unit}
      value={value}
      isQuiet={isQuiet}
      isSigned={isSigned}
      onChange={onChange}
    />
  )
  const letters = <Letters value={font} onChange={(font) => set({ font })} />
  if (!name) {
    return (
      <>
        <NameField />
        {letters}
      </>
    )
  }
  const { at_mm: at, turn } = name
  const place = (at: [number, number]) => set(nameAt(at, turn, facts.recipe.base))
  return (
    <>
      <Faults part="name" />
      <Advice />
      <NameField />
      <Numbers part="name" title={words.size}>
        <Row>
          {field(words.letterHeight, name.letter_mm, (letter_mm) => set({ letter_mm }), {
            aloud: words.letterHeightAloud,
          })}
          {field(words.length, name.length_mm, (name_length_mm) => set({ name_length_mm }))}
          {field(words.raisedBy, name.relief_mm, (relief_mm) => set({ relief_mm }))}
        </Row>
      </Numbers>
      <p className="text-xs text-pretty text-muted-foreground">{words.dragName}</p>
      <Edges value={turn} onChange={(name_turn) => set({ name_turn }).then(showResult)} />
      {letters}
      <ExactPlace>
        {field(words.toTheRight, at[0], (right) => place([right, at[1]]), { isSigned: true })}
        {field(words.toTheBack, at[1], (back) => place([at[0], back]), { isSigned: true })}
        {/* Alone, a direction would send the name back to that edge. */}
        {field(words.direction, turn, (name_turn) => set({ name_at_mm: at, name_turn }), { unit: "°", isSigned: true })}
      </ExactPlace>
    </>
  )
}

/** From where one reads a name at each edge, and how that looks from above. */
const EDGES = [
  ["front", 0, "M8 13h12"],
  ["right", 90, "M23 5.5v7"],
  ["back", 180, "M8 5h12"],
  ["left", -90, "M5 5.5v7"],
] as const

/** Sends the name to an edge, and there it finds its place by itself. */
function Edges({ value, onChange }: { value: number; onChange: (turn: number) => unknown }) {
  const { facts, trial } = useBench()
  const { base } = useTexts()
  const id = useId()
  const isPlaced = !!facts.recipe.base.name_at_mm || !!(trial?.input as InputOf<"set_base">)?.name_at_mm
  return (
    <Field>
      <FieldTitle id={id}>{base.edge}</FieldTitle>
      <ToggleGroup
        aria-labelledby={id}
        variant="outline"
        className="grid w-full grid-cols-4 gap-1.5"
        value={isPlaced ? [] : [String(value)]}
        onValueChange={([turn]) => turn && onChange(Number(turn))}
      >
        {EDGES.map(([edge, turn, line]) => (
          <ToggleGroupItem
            key={edge}
            value={String(turn)}
            aria-label={base.edges[edge]}
            title={base.edges[edge]}
            className="h-10 border-border aria-pressed:border-primary aria-pressed:bg-accent dark:border-input touch:h-11"
          >
            <svg aria-hidden viewBox="0 0 28 18" fill="none" stroke="currentColor" className="size-auto h-5 w-8">
              <rect x=".75" y=".75" width="26.5" height="16.5" rx="4" strokeOpacity=".55" strokeWidth="1.2" />
              <path d={line} strokeWidth="2.6" strokeLinecap="round" />
            </svg>
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
    </Field>
  )
}
