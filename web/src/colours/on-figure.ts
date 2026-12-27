import { partAt } from "@/base/on-figure"
import { useBench } from "@/project/bench"
import type { OnStage } from "@/project/room"
import type { Place } from "@/stage"
import type { Piece } from "./palette"

/** What step 4 does on the figure: a click opens the part that lies there, or the place if its colour can be corrected. */
export function useColoursView(): OnStage {
  const { facts, scene, piece, openPiece, spots } = useBench()
  if (scene?.view !== "figure") return {}
  const { standing, baseTop } = scene
  const hasAll = facts.chosen_colours.figure !== "one"
  const { spot, openSpot } = spots
  const pick = (place: Place | null) => {
    if (!place) return
    const part = standing && partAt(place, standing)
    const next: Piece = !part || part === "stand" ? "figure" : part
    if (next !== piece) openPiece(next)
    // Places of an older figure mean nothing on the one that is being made.
    openSpot(next === "figure" && hasAll && scene.figure === facts.figure ? place : null)
  }
  const isDot = !!spot?.isOpen && spot.isWhole === false
  return {
    onPick: pick,
    isPickCoarse: !hasAll,
    marked: spot?.isOpen && spot.isWhole ? spot.marking : null,
    tint: isDot ? { at: spot.at, reach: spot.sizeMm / 2, isEven: true, baseTop } : null,
  }
}
