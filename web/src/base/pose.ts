import type { Flat } from "@/stage"

/** What somebody has set about how the figure stands, in degrees and mm. */
export interface Pose {
  tip_lengthwise: number
  tip_sideways: number
  turn: number
  sink_mm: number
}

/** Three columns that turn something, and then how far it moves. */
type Way = number[]
const STILL: Way = [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]

/** First `b`, then `a`, without the part that moves. */
const both = (a: Way, b: Way): Way =>
  [0, 1, 2].flatMap((column) =>
    [0, 1, 2].map((row) => [0, 1, 2].reduce((sum, i) => sum + a[3 * i + row] * b[3 * column + i], 0)),
  )
const back = (a: Way): Way => [0, 1, 2].flatMap((column) => [0, 1, 2].map((row) => a[3 * row + column]))

/** Turns around x, then y, then z, as the engine does. */
function turned({ tip_lengthwise, tip_sideways, turn }: Pose): Way {
  const [[cy, sy], [cx, sx], [cz, sz]] = [tip_lengthwise, tip_sideways, turn].map((degrees) => {
    const angle = (degrees * Math.PI) / 180
    return [Math.cos(angle), Math.sin(angle)]
  })
  const lengthwise = [cy, 0, -sy, 0, 1, 0, sy, 0, cy]
  const sideways = [1, 0, 0, 0, cx, sx, 0, -sx, cx]
  return both([cz, sz, 0, -sz, cz, 0, 0, 0, 1], both(sideways, lengthwise))
}

/** Where a place goes. */
export const moved = (way: Way, place: number[]) =>
  [0, 1, 2].map((row) => way[9 + row] + place.reduce((sum, value, i) => sum + way[3 * i + row] * value, 0))

/**
 * How the figure moves on the way to another pose, close enough for a drawing until the engine answers: around the middle
 * of its base. `way` is how it moved to the pose `from`.
 */
export function wayTo(from: Pose, to: Pose, way: Way | null, around: [...Flat, number]): Way | null {
  const isSame = (["tip_lengthwise", "tip_sideways", "turn", "sink_mm"] as const).every((it) => from[it] === to[it])
  if (isSame) return way
  const [by, before] = [both(turned(to), back(turned(from))), way ?? STILL]
  const deeper = [0, 0, to.sink_mm - from.sink_mm]
  const swing = [...by, ...around.map((value, i) => value - deeper[i])]
  const shift = moved(swing, around.map((value, i) => before[9 + i] - value)) // prettier-ignore
  return [...both(by, before), ...shift]
}
