import type { InputOf } from "@/project/bench"
import { NumberField } from "@/parts/number-field"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"
import { Shapes } from "./choices"
import { ExactPlace, Faults, Numbers, Row, useIsByHand } from "./section"
import { useStanding } from "./standing"

/** Shape, size and place of the base. */
export function BasePart() {
  const { facts, trial, change } = useBench()
  const { base: words } = useTexts()
  const { standing } = useStanding()
  const isQuiet = !useIsByHand("base")
  const { shape, move_mm, height_mm } = facts.recipe.base
  const set = (input: InputOf<"set_base">) => change("set_base", input)
  const { base } = standing ?? {}
  const [right, back] = (trial?.input as InputOf<"set_base">)?.move_mm ?? move_mm
  const field = (label: string, value: number, onChange: (value: number) => unknown, isSigned?: boolean) => (
    <NumberField label={label} unit="mm" value={value} isQuiet={isQuiet} isSigned={isSigned} onChange={onChange} />
  )
  return (
    <>
      <Faults part="base" />
      <Shapes value={shape} onChange={(shape) => set({ shape })} />
      {shape !== "none" && base && (
        <>
          <Numbers part="base" title={words.size}>
            <Row>
              {field(shape === "round" ? words.diameter : words.length, base.length_mm, (length_mm) =>
                set({ length_mm }),
              )}
              {shape !== "round" && field(words.width, base.width_mm, (width_mm) => set({ width_mm }))}
              {field(words.thick, height_mm, (height_mm) => set({ height_mm }))}
            </Row>
          </Numbers>
          <p className="text-xs text-pretty text-muted-foreground">{words.dragBase}</p>
          <ExactPlace>
            {field(words.toTheRight, right, (right) => set({ move_mm: [right, back] }), true)}
            {field(words.toTheBack, back, (back) => set({ move_mm: [right, back] }), true)}
          </ExactPlace>
        </>
      )}
    </>
  )
}
