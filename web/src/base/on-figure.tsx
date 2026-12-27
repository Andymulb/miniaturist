import { cn } from "cn"
import { Maximize2Icon, RotateCwIcon } from "lucide-react"
import { useCallback } from "react"

import type { FindingKind, Part, StandingFact } from "@/engine"
import { useBench } from "@/project/bench"
import type { OnStage } from "@/project/room"
import { Handle, Held, Mark, type Flat, type Grip, type Place, type Spot, type Stage } from "@/stage"
import { useTexts } from "@/texts"
import { moved } from "./pose"
import { handlesOf, isInside, pulled, type Handle as Name } from "./pull"
import { useStanding } from "./standing"
import { showPart } from "./view"

/** Less than this beyond the base is no fault for the check either. */
const OVER_MM = 0.5
/** A handle can be taken this far from its middle, in pixels. A finger needs 44 px. */
const REACH = 22
const CURSORS: Partial<Record<Name, string>> = { base: "move", name: "move", turn: "pointer" }

/** What step 3 shows on the figure: marks at the feet, or the base or the name with its handles. A hand can move them. */
export function useBaseView(): OnStage {
  const { facts, scene, stage, part, openPart, trial, tryOut, settle, takeBack } = useBench()
  const recipe = facts.recipe.base
  const shown = scene?.view === "figure" ? scene.standing : null
  const standing = trial?.standing ?? shown
  const { problems, isUnknown, isOff } = useStanding()

  const gripAt = useCallback(
    (x: number, y: number): Grip | null => {
      if (!stage || !standing) return null
      const height = topOf(standing, part)
      const from = stage.onLevel(x, y, height)
      const handle = from && handleAt([x, y], from, standing, part, recipe.shape === "round", stage)
      if (!handle) return null
      const move = (x: number, y: number) => {
        const to = stage.onLevel(x, y, height)
        const change = to && pulled(handle, from, to, standing, recipe)
        if (change) tryOut({ operation: "set_base", ...change })
      }
      return { cursor: CURSORS[handle] ?? "ew-resize", take: () => ({ move, end: settle, cancel: takeBack }) }
    },
    [stage, standing, part, recipe, tryOut, settle, takeBack],
  )

  if (!standing) return {}
  const pick = (place: Place | null) => {
    const next = place && partAt(place, standing)
    if (next && next !== part) openPart(next)
  }
  const isBad = problems.some(({ problem }) =>
    part === "base" ? isOff || problem === "beside_base" : problem === "name_over_edge" || problem === "name_covered",
  )
  return {
    onPick: pick,
    isPickCoarse: true,
    gripAt,
    // A larger base would else be shown with all of the figure, and far away.
    onOtherSize: () => stage && shown && showPart(part, shown, stage),
    outline: outlineOf(standing, part, isBad),
    children:
      part === "stand" ? (
        <Feet
          standing={standing}
          isUnknown={isUnknown}
          within={facts.recipe.height_mm / 8}
          drawn={trial?.preview.way ? shown!.feet.map(({ at }) => moved(trial.preview.way!, at)) : []}
        />
      ) : (
        <Handles standing={standing} problems={problems} isBad={isBad} />
      ),
  }
}

/** How high the open part lies, in mm. */
const topOf = ({ base, name }: StandingFact, part: Part) =>
  (base?.thickness_mm ?? 0) + (part === "name" && name ? name.relief_mm : 0)

/** What a hand takes hold of at a point of the picture. `on` is the same point seen from above, on the open part. */
function handleAt(
  [x, y]: Flat,
  on: Flat,
  standing: StandingFact,
  part: Part,
  isRound: boolean,
  stage: Stage,
): Name | null {
  const { base, name } = standing
  if (!base || part === "stand") return null
  const away = (spot: Spot) => {
    const [right, down] = stage.seenAt(spot)
    return Math.hypot(right - x, down - y)
  }
  const near = [...handlesOf(standing, part, isRound)]
    .map(([handle, spot]) => ({ handle, away: away(spot) }))
    .toSorted((a, b) => a.away - b.away)[0]
  if (near?.away <= REACH) return near.handle
  const top = topOf(standing, part)
  if (part === "name") {
    if (!name) return null
    const middle: Place = [base.middle[0] + name.at_mm[0], base.middle[1] + name.at_mm[1], top]
    return isInside(on, name.corners) || away({ at: middle }) <= REACH ? "name" : null
  }
  if (!isInside(on, base.rim)) return null
  // Whatever stands on the base covers it, and there one turns the view.
  const seen = stage.pick(x, y)
  return seen && seen[2] > top + (name?.relief_mm ?? 0) + 0.2 ? null : "base"
}

/** What a click on the figure means in step 3. */
export function partAt([x, y, z]: Place, { base, name }: StandingFact): Part {
  if (!base || z > base.thickness_mm + (name?.relief_mm ?? 0) + 0.05) return "stand"
  if (name && isInside([x, y], name.corners)) return "name"
  return z > base.thickness_mm + 0.05 ? "stand" : "base"
}

function outlineOf({ base, name }: StandingFact, part: Part, isBad: boolean) {
  if (!base || part === "stand") return null
  if (part === "base") return { points: base.rim.map((at): Place => [...at, base.thickness_mm]), isBad }
  if (!name) return null
  // A little away from the letters, so that it crosses none of them.
  const [a, b, , d] = name.corners
  const [right, up] = [b, d].map(([x, y]) => {
    const far = Math.hypot(x - a[0], y - a[1])
    return [(x - a[0]) / far, (y - a[1]) / far]
  })
  const ways = [[-1, -1], [1, -1], [1, 1], [-1, 1]] // prettier-ignore
  const points = name.corners.map(([x, y], i): Place => [
    x + ways[i][0] * right[0] + ways[i][1] * up[0],
    y + ways[i][0] * right[1] + ways[i][1] * up[1],
    base.thickness_mm + name.relief_mm,
  ])
  return { points, isBad }
}

interface FeetProps {
  standing: StandingFact
  /** Where the feet are drawn while the figure is only being tipped: its legs change when the hand lets go. */
  drawn: number[][]
  /** The engine hasn't said yet which of them stand. */
  isUnknown: boolean
  /** Half as thick as a leg can be, in mm. The marks are in the middle of it. */
  within: number
}

function Feet({ standing, drawn, isUnknown, within }: FeetProps) {
  const t = useTexts()
  const top = topOf(standing, "stand")
  const marks = standing.feet.map(({ at, gap_mm, over_mm, state }, i) => {
    const away = ([x, y]: number[]) => Math.hypot(x - at[0], y - at[1])
    const foot = (drawn.toSorted((a, b) => away(a) - away(b))[0] ?? at) as Place
    const seen: Place = [foot[0], foot[1], Math.max(foot[2], top + 1)]
    if (state !== "stands") {
      const isRaised = state === "raised"
      return (
        <Mark
          key={i}
          at={seen}
          within={within}
          isAlways={!isRaised}
          tone={isRaised ? "warning" : "problem"}
          guess={isRaised}
          radius={3}
          label={t.mm(gap_mm)}
        />
      )
    }
    const isBeside = !!standing.base && over_mm > OVER_MM
    if (!isBeside) return <Held key={i} at={seen} within={within} />
    return (
      <Mark key={i} at={seen} within={within} isAlways tone="problem" radius={3} label={t.repair.over(t.mm(over_mm))} />
    )
  })
  return <div className={cn("contents", isUnknown && "*:opacity-0 *:transition-opacity *:delay-300")}>{marks}</div>
}

interface HandlesProps {
  standing: StandingFact
  problems: FindingKind[]
  isBad: boolean
}

function Handles({ standing, problems, isBad }: HandlesProps) {
  const { facts, part } = useBench()
  const t = useTexts()
  const { base } = standing
  if (!base) return null
  const isRound = facts.recipe.base.shape === "round"
  const over = problems.find((it) => it.problem === "name_over_edge")
  const words: Partial<Record<Name, string>> = {
    length: t.mm(base.length_mm),
    "-width": isRound ? undefined : t.mm(base.width_mm),
    size: over ? t.repair.over(t.mm(over.over_mm)) : isBad ? t.repair.underFigure : undefined,
  }
  return [...handlesOf(standing, part, isRound)].map(([handle, spot]) => (
    <Handle key={handle} {...spot} isBad={isBad} label={words[handle]}>
      {handle === "size" && <Maximize2Icon className="rotate-45" strokeWidth={2.5} />}
      {handle === "turn" && <RotateCwIcon strokeWidth={2.5} />}
    </Handle>
  ))
}
