import { Accordion as Panels } from "@base-ui/react/accordion"
import { cn } from "cn"
import { CheckIcon } from "lucide-react"
import { useEffect, useRef, type ComponentType, type CSSProperties } from "react"

import { STEPS, type Step } from "@/address"
import { BaseStep } from "@/base/base-step"
import { firstFault } from "@/base/faults"
import { ColoursStep } from "@/colours/colours-step"
import { isColoured, lineWords } from "@/colours/words"
import { Accordion, AccordionItem, AccordionTrigger } from "@/components/ui/accordion"
import { Spinner } from "@/components/ui/spinner"
import { doingWords } from "@/drafts/drafts"
import type { Problem, ProjectFacts } from "@/engine"
import { ExportStep } from "@/export/export-step"
import { FilesStep } from "@/files/files-step"
import { isSpotless, placesToFix, sureDifferences } from "@/next"
import { RepairStep } from "@/repair/repair-step"
import { useTexts, type Texts } from "@/texts"
import { useBench, type Bench } from "./bench"

/** What each step shows while it is open: a `StepBody` and below it a `Foot`. */
const PANELS: Record<Step, ComponentType> = {
  files: FilesStep,
  repair: RepairStep,
  base: BaseStep,
  colours: ColoursStep,
  export: ExportStep,
}

/** The four steps. One of them is always open; the others show their result in one line. */
export function Steps() {
  const { facts, colours, step: open, goTo, working, colouring } = useBench()
  const t = useTexts()
  const all = useRef<HTMLDivElement>(null)
  const last = useRef(open)
  useEffect(() => {
    if (last.current === open) return
    last.current = open
    // The button that led here goes away, and with it the focus of the keyboard.
    const { activeElement: focused, body } = document
    const title = all.current?.querySelector<HTMLElement>("[aria-expanded=true]")
    if (focused === body || all.current?.contains(focused)) title?.focus({ preventScroll: true })
  }, [open])
  const titles: Record<Step, string> = {
    files: t.files.title,
    repair: t.repair.title,
    base: t.base.title,
    colours: t.colours.title,
    export: t.exporting.title,
  }
  return (
    <Accordion
      ref={all}
      aria-label={t.common.steps}
      className="min-h-0 flex-1 tight:grid tight:grid-cols-(--steps) tight:grid-rows-[auto_minmax(0,1fr)]"
      style={{ "--steps": STEPS.map((step) => (step === open ? "minmax(0,1fr)" : "auto")).join(" ") } as CSSProperties}
      value={[open]}
      onValueChange={([step]) => step && goTo(step as Step)}
    >
      {STEPS.map((step, i) => {
        const isOpen = step === open
        const { line, isDone } = resultOf(step, { ...facts, colours }, { working, colouring }, t)
        const Panel = PANELS[step]
        return (
          <AccordionItem
            key={step}
            value={step}
            className={cn("shrink-0 tight:contents", isOpen && "flex min-h-0 flex-1 flex-col")}
          >
            <AccordionTrigger className="items-center rounded-none px-4 py-2.5 tight:h-12 tight:px-3 tight:border-x-0 tight:border-t-0 tight:border-b-border tight:[&_[data-slot=accordion-trigger-icon]]:hidden hover:bg-muted hover:no-underline focus-visible:ring-inset short:py-1.5">
              <StepNumber number={i + 1} isOpen={isOpen} isDone={isDone} isBusy={step === "colours" && !!colouring} />
              <span className="min-w-0 flex-1 tight:block! short:flex short:items-baseline short:gap-3">
                <span className={cn("block shrink-0 text-md", !isOpen && "tight:sr-only")}>{titles[step]}</span>
                {!isOpen && (
                  <span className="block truncate text-xs font-normal text-muted-foreground tight:sr-only">{line}</span>
                )}
              </span>
            </AccordionTrigger>
            <Panels.Panel className="tight:col-span-full tight:row-start-2 flex min-h-0 flex-1 flex-col outline-none">
              <Panel />
            </Panels.Panel>
          </AccordionItem>
        )
      })}
    </Accordion>
  )
}

function StepNumber(props: { number: number; isOpen: boolean; isDone: boolean; isBusy: boolean }) {
  const { number, isOpen, isDone, isBusy } = props
  return (
    <span
      aria-hidden
      className={cn(
        "mr-3 grid size-6 tight:only-of-type:mr-0 shrink-0 place-items-center rounded-full border text-2xs",
        isOpen
          ? "border-primary bg-primary text-primary-foreground"
          : isDone
            ? "border-primary text-primary"
            : "border-input text-muted-foreground",
      )}
    >
      {isBusy ? <Spinner className="size-3.5" /> : isDone && !isOpen ? <CheckIcon className="size-3.5" /> : number}
    </span>
  )
}

/** The result of a step in one line, and whether nothing is left to do there. */
function resultOf(
  step: Step,
  facts: ProjectFacts,
  { working, colouring }: Pick<Bench, "working" | "colouring">,
  t: Texts,
): { line: string; isDone: boolean } {
  const { recipe, photos, print_check, exports } = facts
  switch (step) {
    case "files":
      return { line: t.files.line(t.mm(recipe.height_mm), photos.length), isDone: true }
    case "repair": {
      if (!print_check) return { line: working ? t.repair.checking : t.repair.noFigure, isDone: false }
      const places = placesToFix(facts)
      if (places > 0) return { line: t.repair.toRepair(places), isDone: false }
      const { passed, problems, warnings } = print_check
      const isDone = passed && sureDifferences(facts).length === 0
      if (!passed) return { line: t.repair.notPassed(problems.length - warnings), isDone }
      return { line: isSpotless(facts) ? t.repair.nothingLeft : t.repair.nothingWeakLeft, isDone }
    }
    case "base": {
      const { shape, name } = recipe.base
      const fault = firstFault(facts)
      if (fault) return { line: faultLine(fault, t), isDone: false }
      const line = shape === "none" ? t.base.noBase : t.base.line(t.base.shapes[shape], name)
      return { line, isDone: name !== "" || exports.length > 0 }
    }
    case "colours": {
      const { colours } = facts
      if (colouring) return { line: doingWords(colouring.doing, null, t), isDone: false }
      const isDone = (!!colours && isColoured(colours)) || exports.length > 0
      return { line: lineWords(colours, t), isDone }
    }
    case "export": {
      const last = exports.at(-1)
      if (!last) return { line: t.exporting.notYet, isDone: false }
      const isCurrent = facts.changed_since_export === false
      return { line: isCurrent ? t.exporting.done(t.when(last.time)) : t.exporting.changedSince, isDone: isCurrent }
    }
  }
}

/** What is wrong in step 3, in as few words as a closed step has room for. */
function faultLine(fault: Problem, t: Texts): string {
  const { faults } = t.base
  if (fault.problem === "foot_hangs") return faults.foot_hangs(fault.feet)
  return fault.problem in faults ? faults[fault.problem as Exclude<keyof typeof faults, "foot_hangs">] : ""
}
