import { useEffect } from "react"

import { partAt } from "@/base/on-figure"
import { differencesOf } from "@/photo/match"
import { differenceWords } from "@/photo/words"
import { useBench, type Chosen } from "@/project/bench"
import type { OnStage } from "@/project/room"
import { carried, Pin, Ring, type Place } from "@/stage"
import { useTexts } from "@/texts"
import { heightOfCut, middleOf, type Plan } from "./plan"
import { problemWords } from "./words"

/** What step 2 shows on the figure: rings around problems, the chosen place, the area of a repair, the cut. */
export function useRepairView(): OnStage {
  const { facts, step, scene, chosen, choose, plan, adjust, goTo, openPart, working } = useBench()
  const isHere = scene?.view === "figure"
  const mesh = isHere ? scene.mesh : null

  // Somebody else has changed the figure while a place was chosen on it.
  useEffect(() => {
    if (!mesh || !chosen || !("place" in chosen) || !plan) return
    const place = isHere && scene.before && carried(plan.at, scene.before.mesh, mesh)
    if (!place) choose(null)
    else if (place !== plan.at) adjust({ at: place })
  }, [mesh])

  if (!isHere) return {}
  const { baseTop } = scene
  const pick = (place: Place | null) => {
    if (!place) return
    const isHole = step === "repair" && plan?.tool === "close-hole"
    const part = scene.standing && partAt(place, scene.standing)
    if (!isHole && part && part !== "stand") return openPart(part)
    goTo("repair")
    choose({ place })
  }
  if (step !== "repair") return { onPick: pick }
  return {
    onPick: pick,
    holeReach: plan?.tool === "close-hole" ? plan.reach : undefined,
    tint: plan && areaOf(plan, baseTop),
    cut: plan?.tool === "cut-flat" ? heightOfCut(plan, facts) : null,
    children: (
      <>
        {/* While the figure is made anew, its places are those of the old one. */}
        {scene.figure === facts.figure && !working?.isChange && <Rings chosen={chosen} />}
        {plan && plan.tool !== "cut-flat" && <Pin at={plan.tool === "close-hole" ? middleOf(plan) : plan.at} />}
      </>
    ),
  }
}

function areaOf(plan: Plan, baseTop: number) {
  if (plan.tool === "remove" || plan.tool === "cut-flat") return null
  return { at: middleOf(plan), reach: plan.reach, strength: plan.tool === "smooth" ? plan.strength : 1, baseTop }
}

/** Rings around everything that somebody should look at: what the check has found, where the photos differ, guesses. */
function Rings({ chosen }: { chosen: Chosen | null }) {
  const { facts, choose, open } = useBench()
  const t = useTexts()
  return (
    <>
      {facts.print_check?.problems.map((problem) => {
        const { title, ring } = problemWords(problem, t, facts.recipe.base.shape !== "none")
        const isChosen = !!chosen && "problem" in chosen && chosen.problem === problem.id
        const isBad = problem.severity === "fails"
        return (
          <Ring
            key={problem.id}
            at={problem.at}
            tone={isBad ? "problem" : "warning"}
            // A dozen warnings with words would hide the figure.
            label={isBad || isChosen ? ring : undefined}
            name={title}
            chosen={isChosen}
            onClick={() => choose({ problem: problem.id })}
          />
        )
      })}
      {differencesOf(facts).map(({ photo, index, difference }) => {
        const { title, ring } = differenceWords(difference, t)
        return (
          <Ring
            key={`${photo} ${index}`}
            at={difference.at}
            tone={difference.is_sure ? "problem" : "warning"}
            guess={!difference.is_sure}
            label={ring}
            name={title}
            onClick={() => open({ photo, difference: index })}
          />
        )
      })}
      {facts.notes.map(
        (note, i) =>
          note.note === "made_up" && (
            <Ring
              key={i}
              at={note.at}
              tone="warning"
              guess
              label={t.repair.notes.madeUpHere}
              name={t.repair.notes.madeUp(t.percent(note.share))}
            />
          ),
      )}
    </>
  )
}
