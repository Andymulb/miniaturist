import { ArrowLeftIcon } from "lucide-react"
import { useEffect, useRef } from "react"

import { Button } from "@/components/ui/button"
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group"
import { Slider } from "@/components/ui/slider"
import { NumberField } from "@/parts/number-field"
import { useBench } from "@/project/bench"
import { Foot, StepBody } from "@/project/foot"
import { useTexts } from "@/texts"
import { inputOf, LEAST, mostMaterial, SMALLEST_REACH, TOOLS, type Plan, type Tool } from "./plan"
import { planWords, problemWords, toolWords } from "./words"

/** The tools for a chosen place. The area shows on the figure at once, and the button says what will happen. */
export function PlacePanel({ plan }: { plan: Plan }) {
  const { facts, chosen, choose, adjust, change, working, stage } = useBench()
  const t = useTexts()
  const { repair } = t
  const back = useRef<HTMLButtonElement>(null)
  const close = () => choose(null)

  useEffect(() => {
    // The row that led here is gone, and with it the focus of the keyboard.
    if (document.activeElement === document.body) back.current?.focus()
  }, [])
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      const isElsewhere = event.target instanceof Element && event.target.closest("input, [role=dialog], [role=menu]")
      if (event.key === "Escape" && !event.defaultPrevented && !isElsewhere) close()
    }
    window.addEventListener("keydown", press)
    return () => window.removeEventListener("keydown", press)
  })

  const take = (tool: Tool) =>
    adjust({ tool, hole: tool === "close-hole" ? (stage?.holeNear(plan.at, plan.reach) ?? null) : null })
  const setReach = (reach: number) =>
    adjust(plan.hole ? { reach, hole: stage?.holeNear(plan.hole, reach) ?? plan.hole } : { reach })
  const doIt = () => change("repair", { ...inputOf(plan, facts), figure: facts.figure ?? undefined })

  const problem = chosen && "problem" in chosen && facts.print_check?.problems.find(({ id }) => id === chosen.problem)
  const isOnBase = facts.recipe.base.shape !== "none"
  const { title, more } = problem
    ? problemWords(problem, t, isOnBase)
    : { title: repair.place(t.mm(plan.at[2])), more: null }
  const { tool, reach, amount, strength, cut } = plan
  const { height_mm } = facts.recipe
  const most = mostMaterial(plan, facts)
  const hasNoMore = tool === "thicken" && most < LEAST
  return (
    <>
      <StepBody>
        <div className="-ml-2 flex items-start gap-1.5">
          <Button
            ref={back}
            variant="ghost"
            size="icon-sm"
            title={repair.backToList}
            aria-label={repair.backToList}
            onClick={close}
          >
            <ArrowLeftIcon />
          </Button>
          <div className="min-w-0 pt-1">
            <h3 className="font-medium">{title}</h3>
            {more && <p className="text-xs text-muted-foreground">{more}</p>}
          </div>
        </div>
        <RadioGroup
          aria-label={repair.tool}
          className="mt-2 -ml-2 w-auto gap-0"
          value={tool}
          onValueChange={(tool) => take(tool as Tool)}
        >
          {TOOLS.map((id) => (
            <label key={id} className="flex gap-2.5 rounded-md px-2 py-1.5 hover:bg-muted touch:py-3">
              <RadioGroupItem value={id} className="mt-0.5" />
              <span className="min-w-0">
                <span className={tool === id ? "font-medium" : undefined}>{repair.tools[id]}</span>
                {tool === id && (
                  <span className="block text-xs text-pretty text-muted-foreground">{toolWords(plan, t)}</span>
                )}
              </span>
            </label>
          ))}
        </RadioGroup>
        <div className="mt-4 space-y-4">
          {(tool === "thicken" || tool === "smooth" || tool === "close-hole") && (
            <Size
              label={repair.reach}
              value={reach}
              from={SMALLEST_REACH}
              to={Math.max(height_mm / 4, plan.suggested?.reach ?? 0)}
              onChange={setReach}
            />
          )}
          {tool === "thicken" && !hasNoMore && (
            <Size
              label={repair.amount}
              value={amount}
              from={LEAST}
              to={Math.min(2, most)}
              onChange={(amount) => adjust({ amount })}
            />
          )}
          {tool === "smooth" && (
            <Size
              label={repair.strength}
              unit="%"
              step={5}
              value={100 * strength}
              from={5}
              to={100}
              onChange={(percent) => adjust({ strength: percent / 100 })}
            />
          )}
          {tool === "cut-flat" && (
            <Size
              label={repair.cut}
              value={cut}
              from={LEAST}
              to={Math.min(5, height_mm / 3)}
              onChange={(cut) => adjust({ cut })}
            />
          )}
          {hasNoMore && <p className="text-pretty text-muted-foreground">{repair.noMore}</p>}
        </div>
      </StepBody>
      <Foot>
        <Button size="lg" className="w-full" disabled={!!working || hasNoMore} onClick={doIt}>
          {planWords(plan, t)}
        </Button>
      </Foot>
    </>
  )
}

interface SizeProps {
  label: string
  /** "mm" if left out. */
  unit?: string
  value: number
  /** The usual sizes. Whoever types a number may use everything that the engine allows. */
  from: number
  to: number
  step?: number
  onChange: (value: number) => void
}

function Size({ label, unit = "mm", value, from, to, step = 0.1, onChange }: SizeProps) {
  return (
    <NumberField label={label} unit={unit} value={value} onChange={onChange}>
      <div className="order-first flex w-48 items-center shrink-0 pr-2">
        <Slider
          aria-label={label}
          value={[Math.min(Math.max(value, from), to)]}
          min={from}
          max={to}
          step={step}
          onValueChange={(value) => onChange(Math.round([value].flat()[0] * 1000) / 1000)}
        />
      </div>
    </NumberField>
  )
}
