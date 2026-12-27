import { CheckIcon, ChevronDownIcon } from "lucide-react"
import { useEffect, useRef } from "react"

import { partOf } from "@/base/faults"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import type { PrintCheck, Problem, ProjectFacts } from "@/engine"
import { isSpotless } from "@/next"
import { Link } from "@/parts/links"
import { Row } from "@/parts/row"
import { useBench } from "@/project/bench"
import { useNext } from "@/project/next-button"
import { useTexts } from "@/texts"
import { Notes } from "./notes"
import { kindsOf, kindWords, lastRepairWords, problemWords, ruleWords } from "./words"

interface PrintListProps {
  facts: ProjectFacts
  check: PrintCheck
  /** The problem that was open before. */
  last?: string
}

/** What the check has found, one line for each kind of problem, and what else is worth knowing about the figure. */
export function PrintList({ facts, check, last }: PrintListProps) {
  const { open, goTo, openPart, turnUp, view } = useBench()
  const t = useTexts()
  const list = useRef<HTMLUListElement>(null)
  useEffect(() => {
    // The panel for this problem is gone, and with it the focus of the keyboard.
    if (last && document.activeElement === document.body) {
      list.current?.querySelector<HTMLElement>(`[data-problem="${last}"]`)?.focus()
    }
  }, [last])
  const { problems } = check
  const done = lastRepairWords(facts, t)
  // No tool helps against these, but the base does and how the figure stands.
  const show = (problem: Problem) => {
    const part = partOf(problem)
    if (part) openPart(part)
    else open({ problem: problem.id })
  }
  const { action } = useNext()
  // Only the figure takes clicks, and the line above the button may already say the same.
  const isSaid = action.do === "fix" && action.countFirst
  const byHand = view === "figure" && !isSaid && t.repair.byHand
  // Only a photo tells which side is up.
  const mayLie = facts.photos.length === 0
  return (
    <div className="space-y-3">
      {mayLie && !done && (
        <p className="px-2 text-xs text-muted-foreground">
          {t.repair.lying}{" "}
          <Link
            onClick={() => {
              goTo("files")
              turnUp(true)
            }}
          >
            {t.files.whichSide}
          </Link>
        </p>
      )}
      {done && (
        <p className="flex gap-2.5 px-2 text-primary" role="status">
          <CheckIcon aria-hidden className="mt-0.5 size-4 shrink-0" />
          {done}
        </p>
      )}
      {problems.length > 0 ? (
        <>
          <ul ref={list}>
            {kindsOf(problems).map((kind) => (
              <li key={kind[0].id}>
                {kind.length > 1 ? (
                  <Kind problems={kind} last={last} onChoose={show} />
                ) : (
                  <Place problem={kind[0]} onChoose={show} />
                )}
              </li>
            ))}
          </ul>
          <p className="px-2 text-xs text-pretty text-muted-foreground">
            {ruleWords(check, t)} {byHand}
          </p>
        </>
      ) : (
        <p className="px-2 text-pretty text-muted-foreground">
          {isSpotless(facts) ? t.repair.nothingLeft : t.repair.nothingWeakLeft}. {byHand}
        </p>
      )}
      {facts.notes.length > 0 && <Notes facts={facts} />}
    </div>
  )
}

const toneOf = ({ severity }: Problem) => (severity === "fails" ? "problem" : "warning")

interface PlaceProps {
  problem: Problem
  /** The line above has already said what it means. */
  isShort?: boolean
  onChoose: (problem: Problem) => void
}

function Place({ problem, isShort, onChoose }: PlaceProps) {
  const { recipe } = useBench().facts
  const { title, more } = problemWords(problem, useTexts(), recipe.base.shape !== "none")
  return (
    <Row
      data-problem={problem.id}
      tone={toneOf(problem)}
      title={title}
      more={!isShort && more}
      onClick={() => onChoose(problem)}
    />
  )
}

interface KindProps {
  problems: Problem[]
  last?: string
  onChoose: (problem: Problem) => void
}

/** Several places of a kind in one line. A click unfolds them. */
function Kind({ problems, last, onChoose }: KindProps) {
  const { recipe } = useBench().facts
  const words = kindWords(problems, useTexts(), recipe.base.shape !== "none")
  const chevron = (
    <ChevronDownIcon
      aria-hidden
      className="mt-0.5 size-4 shrink-0 text-muted-foreground transition-transform group-data-panel-open:rotate-180"
    />
  )
  return (
    <Collapsible defaultOpen={problems.some(({ id }) => id === last)}>
      <CollapsibleTrigger render={<Row className="group" tone={toneOf(problems[0])} {...words} end={chevron} />} />
      <CollapsibleContent>
        <ul className="pl-6.5">
          {problems.map((problem) => (
            <li key={problem.id}>
              <Place isShort problem={problem} onChoose={onChoose} />
            </li>
          ))}
        </ul>
      </CollapsibleContent>
    </Collapsible>
  )
}
