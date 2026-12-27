import type { Part, StandingFact } from "@/engine"
import type { Stage } from "@/stage"

/** The side that faces the reader of the name, or the nearer one of the two long ones. */
function sideOf({ base, name }: StandingFact, now: number): number {
  if (name) return name.turn
  const isDeep = !!base && base.width_mm > base.length_mm
  const sides = isDeep ? [90, 270] : [0, 180]
  const away = (side: number) => Math.cos(((side - now) * Math.PI) / 180)
  return away(sides[0]) >= away(sides[1]) ? sides[0] : sides[1]
}

/** Room for the handles around a base, in pixels. */
const KEEP = 40
/** How much of the figure above its base is shown with it, in mm. */
const ABOVE = 16

/** Flies to where one sees best what a part of step 3 is about. */
export function showPart(part: Part, standing: StandingFact, stage: Stage) {
  const { base } = standing
  // The feet are seen from low down, with all of the figure above them. In front is where the name is read.
  if (part === "stand" || !base) {
    return stage.lookFrom(sideOf({ ...standing, name: null }, standing.name?.turn ?? stage.turnOfEye) - 20, 8)
  }
  const ends = (by: typeof Math.min, z: number) =>
    [...[0, 1].map((axis) => by(...base.rim.map((point) => point[axis]))), z] as [number, number, number]
  const box = { low: ends(Math.min, 0), high: ends(Math.max, base.thickness_mm + ABOVE) }
  stage.lookFrom(sideOf(standing, stage.turnOfEye) - 8, 40, box, KEEP)
}
