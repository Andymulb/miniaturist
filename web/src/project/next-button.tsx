import { useRef } from "react"

import { useAsked } from "@/agents/asked"
import { partOf } from "@/base/faults"
import { Button } from "@/components/ui/button"
import type { Base, ProjectFacts } from "@/engine"
import { exportOf } from "@/export/out"
import { changeWords } from "@/history/words"
import { modelInUse, whatNext, type Action, type WhatNext } from "@/next"
import { differencesOf } from "@/photo/match"
import { problemWords } from "@/repair/words"
import { useTexts, type Texts } from "@/texts"
import { hasFailed, useBench, type Bench, type InputOf } from "./bench"

/** What the filled button of the open step does. */
export function useNext(): WhatNext {
  const { facts, step, part, view, left, refused, working } = useBench()
  const now = whatNext(facts, { step, part, view, left, hasFailed: hasFailed(refused) })
  // While something goes on, the words stay. "Make the figure" would only flash until the next one is there.
  const last = useRef(now)
  if (!working) last.current = now
  return last.current
}

/**
 * The filled button that `whatNext` finds, and a second one for whoever wants something else. With `first`, that is the filled
 * one, and what `whatNext` finds is beside it.
 */
export function NextButton({ first }: { first?: Pick<WaysProps, "button" | "onClick"> }) {
  const bench = useBench()
  const { facts, leave, show, chooseModel, goToDrafts } = bench
  const t = useTexts()
  const { next: words, leaveIt } = t.common
  const { action, leave: key } = useNext()
  const goOn = () => {
    leave(key!)
    show("figure")
  }
  if (first) {
    const { button } = wordsFor(action, bench, t)
    return <Ways {...first} other={{ button, onClick: () => act(action, bench, t), isOutlined: true }} />
  }
  if (action.do === "leave_differences") {
    return (
      <Ways
        {...wordsFor(action, bench, t)}
        onClick={goOn}
        other={
          isFromPhoto(facts)
            ? { button: t.drafts.chooseOther, onClick: goToDrafts, isOutlined: true }
            : { button: words.otherModel, onClick: chooseModel, isOutlined: true }
        }
      />
    )
  }
  const isRepair = action.do === "fix" || action.do === "look_at"
  return (
    <Ways
      {...wordsFor(action, bench, t)}
      onClick={() => act(action, bench, t)}
      other={key ? { button: isRepair ? words.skip : leaveIt, onClick: goOn } : undefined}
    />
  )
}

/** Another draft is nearer than a 3D model from elsewhere. */
const isFromPhoto = (facts: ProjectFacts) => facts.drafts.length > 0 || modelInUse(facts)?.draft != null

interface WaysProps {
  button: string
  /** Stands above the button. */
  why?: string
  onClick: () => unknown
  isOff?: boolean
  /** What one can do instead. */
  other?: { button: string; onClick: () => unknown; isOutlined?: boolean }
}

/** The one filled button of the window: it says what comes next, and above it why. Below it is another way. */
export function Ways({ button, why, onClick, isOff, other }: WaysProps) {
  const { facts, working } = useBench()
  const isAsked = !!useAsked(facts.project)
  return (
    <>
      {why && <p className="text-xs text-pretty text-muted-foreground">{why}</p>}
      {/* While an agent asks something, its answer is the filled button. */}
      <Button
        size="lg"
        variant={isAsked ? "outline" : "default"}
        className="w-full"
        disabled={!!working || isOff}
        onClick={onClick}
      >
        <span className="truncate">{button}</span>
      </Button>
      {other && (
        <Button
          variant={other.isOutlined ? "outline" : "ghost"}
          className="w-full"
          disabled={!!working}
          onClick={other.onClick}
        >
          <span className="truncate">{other.button}</span>
        </Button>
      )}
    </>
  )
}

function act(action: Action, bench: Bench, t: Texts) {
  const { facts, step, change, goTo, openPart, showResult, show, paint, open } = bench
  const { chooseFiles, chooseModel, goToDrafts, turnUp } = bench
  const figure = facts.figure ?? undefined
  switch (action.do) {
    case "add_other_model":
      return isFromPhoto(facts) ? goToDrafts() : chooseModel()
    case "choose_another_draft":
      return goToDrafts()
    case "add_photo":
      return chooseFiles()
    case "make_figure":
    case "compare":
      return change("check_print", {})
    case "undo":
      return change("undo", { change: action.change })
    case "turn_up":
      return change("change_settings", { up: action.up })
    case "show_up":
      goTo("files")
      return turnUp(true)
    case "mark_subject":
    case "correct_cut_out":
      return paint(action.photo)
    case "look_at_differences": {
      const [largest] = differencesOf(facts)
      return largest ? open({ photo: largest.photo, difference: largest.index }) : show("photo")
    }
    case "widen_base":
      return action.isThere ? change("set_base", widened(facts.recipe.base)) : openPart("base")
    case "look_at":
      return open({ problem: action.problem })
    case "fix":
      return change("repair", { action: "fix", figure })
    case "fit": {
      const result = change("repair", { action: "fix", problem: action.problem, figure })
      // It may be read from another side now.
      return step === "base" && action.part === "name" ? result.then(showResult) : result
    }
    case "go":
      return goTo(action.step)
    case "export":
      return change("export", exportOf(bench, t))
  }
}

/** How much one click adds to a base that is too small. */
const WIDER_MM = 5
/** The engine takes no wider rim. */
const WIDEST_MM = 50

const widened = ({ shape, margin_mm }: Base): InputOf<"set_base"> =>
  shape === "none" ? { shape: "oval" } : { margin_mm: Math.min(margin_mm + WIDER_MM, WIDEST_MM) }

function standWords(isThere: boolean, { recipe, print_check }: ProjectFacts, t: Texts) {
  const { base, common } = t
  if (recipe.base.shape === "none") return { button: base.giveBase, why: common.next.standWhy }
  if (!isThere) return { button: common.next.stand, why: common.next.standWhy }
  const falls = print_check?.problems.find((it) => it.problem === "topples")
  const why = falls && falls.degrees > 0 ? base.falls(t.degrees(falls.degrees)) : common.next.standWhy
  return { button: base.wider(t.mm(WIDER_MM)), why }
}

function wordsFor(action: Action, { facts, step, part }: Bench, t: Texts): { button: string; why?: string } {
  const { next } = t.common
  switch (action.do) {
    case "make_figure":
      return { button: next.make }
    case "undo": {
      const entry = facts.history.find(({ id }) => id === action.change)!
      return { button: t.history.undoThis(changeWords(entry, t)) }
    }
    case "turn_up":
      return { button: next.turnUp, why: action.isSure ? next.turnUpWhy : next.turnUpMaybe }
    case "show_up":
      return { button: t.files.whichSide, why: next.whichSideWhy }
    case "mark_subject":
      return { button: next.giveCutOut, why: next.giveCutOutWhy }
    case "choose_another_draft":
      return { button: t.drafts.chooseOther, why: next.anotherDraftWhy }
    case "correct_cut_out":
      return { button: t.files.correct, why: next.checkCutOutWhy }
    case "add_photo":
      return { button: next.addPhoto, why: next.addPhotoWhy }
    case "compare":
      return { button: next.compare }
    case "look_at_differences":
      return { button: next.differences(action.places) }
    case "leave_differences":
      return { button: next.goOn, why: next.goOnWhy }
    case "add_other_model":
      return { button: isFromPhoto(facts) ? t.drafts.chooseOther : next.addOtherModel }
    case "widen_base":
      return standWords(action.isThere, facts, t)
    case "look_at":
      return { button: next.look, why: next.lookWhy }
    case "fit": {
      const problem = facts.print_check?.problems.find(({ id }) => id === action.problem)
      // It stands above the tools for it already. While the next figure is made, there is no check.
      if (!problem || (step === "base" && partOf(problem) === part)) return { button: next.fit[action.part] }
      const { title, more } = problemWords(problem, t, facts.recipe.base.shape !== "none")
      return {
        button: next.fit[action.part],
        why: [title, more]
          .filter(Boolean)
          .map((it) => `${it}.`)
          .join(" "),
      }
    }
    case "fix": {
      const could = action.inFigure && next.couldBreak(action.places)
      const count = action.inFigure ? next.countFirst : next.countFirstElsewhere
      const why = [could, action.countFirst && count].filter(Boolean).join(" ")
      return { button: next.fix(action.places), why }
    }
    case "go":
      return {
        button: {
          files: next.repair,
          repair: next.repair,
          base: next.base,
          colours: next.colours,
          export: next.toExport,
        }[action.step],
      }
    case "export":
      // The last moment before the print, and nobody gets around it.
      return { button: action.anyway ? next.exportAnyway : next.export, why: next.count }
  }
}
