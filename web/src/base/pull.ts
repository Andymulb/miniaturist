import type { Base, BaseFact, NameFact, StandingFact } from "@/engine"
import type { InputOf } from "@/project/bench"
import { direction } from "@/parts/direction"
import type { Flat, Spot } from "@/stage"

/** What a hand can take hold of: the part itself, or one of its handles. A minus is on the left or in front. */
export type Handle = "base" | "length" | "-length" | "width" | "-width" | "name" | "size" | "turn"

/** A change of base or name. */
export interface Pulled {
  input: InputOf<"set_base">
  /** Draws it at once, before the engine has answered. */
  guess: (standing: StandingFact) => StandingFact
}

/** The engine takes nothing beyond these, in mm. */
const SIZES = [10, 500]
const FARTHEST = 250
const LARGEST_LETTER = 100
/** So near, a base goes back to its automatic place, and a name to a straight direction. */
const SNAP_MM = 1.5
const SNAP_DEGREES = 5
/** How far the handles of a name stand away from it, in pixels. */
const AWAY = 20

const between = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high)
const halves = (mm: number) => Math.round(2 * mm) / 2 || 0
const far = (mm: number) => between(halves(mm), -FARTHEST, FARTHEST)
const middleOf = ([a, , c]: Flat[]): Flat => [(a[0] + c[0]) / 2, (a[1] + c[1]) / 2]

/** Whether a point lies inside of an outline without dents that goes counter-clockwise. */
export const isInside = ([x, y]: Flat, outline: Flat[]) =>
  outline.every(([ax, ay], i) => {
    const [bx, by] = outline[(i + 1) % outline.length]
    return (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0
  })

/** Where the handles are. */
export function handlesOf({ base, name }: StandingFact, part: string, isRound: boolean): Map<Handle, Spot> {
  if (!base) return new Map()
  const { middle, length_mm, thickness_mm: top } = base
  if (part === "base") {
    const [length, width] = [length_mm / 2, (isRound ? length_mm : base.width_mm) / 2]
    const spot = (x: number, y: number): Spot => ({ at: [middle[0] + x, middle[1] + y, top] })
    return new Map([
      ["length", spot(length, 0)],
      ["-width", spot(0, -width)],
      ["-length", spot(-length, 0)],
      ["width", spot(0, width)],
    ])
  }
  if (part !== "name" || !name) return new Map()
  const [a, b, c, d] = name.corners
  const height = top + name.relief_mm
  const of = middleOf(name.corners)
  const beside = ([p, q]: [Flat, Flat]): Spot => ({
    at: [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2, height],
    awayFrom: { at: [...of, height], pixels: AWAY },
  })
  return new Map([
    ["size", beside([b, c])],
    ["turn", beside([a, d])],
  ])
}

/** What a hand has done that pulls a handle from one place to another, both at the height of the base's upper side. */
export function pulled(
  handle: Handle,
  from: Flat,
  to: Flat,
  { base, name }: StandingFact,
  recipe: Base,
): Pulled | null {
  if (!base) return null
  const [right, back] = [to[0] - from[0], to[1] - from[1]]
  if (handle === "base") {
    const [x, y] = [recipe.move_mm[0] + right, recipe.move_mm[1] + back]
    const move_mm: Flat = Math.hypot(x, y) < SNAP_MM ? [0, 0] : [far(x), far(y)]
    const middle: Flat = [0, 1].map((i) => base.middle[i] + move_mm[i] - recipe.move_mm[i]) as Flat
    return { input: { move_mm }, guess: (now) => withBase(now, { middle }) }
  }
  if (handle === "name" || handle === "size" || handle === "turn") {
    return name && pulledName(handle, from, to, name, recipe)
  }
  const isWidth = handle.endsWith("width")
  const outwards = (isWidth ? back : right) * (handle.startsWith("-") ? -1 : 1)
  const isRound = recipe.shape === "round"
  const before = isWidth && !isRound ? base.width_mm : base.length_mm
  const size = between(halves(before + 2 * outwards), SIZES[0], SIZES[1])
  if (isRound) return { input: { length_mm: size }, guess: (now) => withBase(now, { length_mm: size, width_mm: size }) }
  const change = isWidth ? { width_mm: size } : { length_mm: size }
  return { input: change, guess: (now) => withBase(now, change) }
}

/** Puts a name at a place. Its direction only comes with it if it would be another one there. */
export const nameAt = (name_at_mm: Flat, turn: number, recipe: Base): InputOf<"set_base"> =>
  // At a place of its own, a name reads from the front as long as nobody has said otherwise.
  turn === (recipe.name_turn ?? 0) ? { name_at_mm } : { name_at_mm, name_turn: turn }

function pulledName(handle: "name" | "size" | "turn", from: Flat, to: Flat, name: NameFact, recipe: Base): Pulled {
  const middle = middleOf(name.corners)
  if (handle === "size") {
    const [[ax, ay], [bx, by]] = name.corners
    const along = Math.hypot(bx - ax, by - ay)
    const outwards = ((to[0] - from[0]) * (bx - ax) + (to[1] - from[1]) * (by - ay)) / along
    const letter = halves(name.letter_mm * (1 + (2 * outwards) / along))
    const letter_mm = between(letter, name.smallest_letter_mm, LARGEST_LETTER)
    return { input: { letter_mm }, guess: (now) => withName(now, { letter_mm }) }
  }
  let { at_mm: at, turn } = name
  if (handle === "name") at = [far(at[0] + to[0] - from[0]), far(at[1] + to[1] - from[1])]
  else {
    const angle = ([x, y]: Flat) => (Math.atan2(y - middle[1], x - middle[0]) * 180) / Math.PI
    const wanted = direction(turn + angle(to) - angle(from))
    const quarter = 90 * Math.round(wanted / 90)
    turn = direction(Math.round(Math.abs(wanted - quarter) < SNAP_DEGREES ? quarter : wanted))
  }
  // Alone, a direction would send the name back to that edge.
  const input = handle === "turn" ? { name_at_mm: at, name_turn: turn } : nameAt(at, turn, recipe)
  return { input, guess: (now) => withName(now, { at_mm: at, turn }) }
}

type Sizes = Partial<Pick<BaseFact, "middle" | "length_mm" | "width_mm">>

/** The same with its base larger or somewhere else. The name goes along. */
export function withBase(standing: StandingFact, sizes: Sizes): StandingFact {
  const { base, name } = standing
  if (!base) return standing
  const next = { ...base, ...sizes }
  const [x, y] = [next.length_mm / base.length_mm, next.width_mm / base.width_mm]
  const shifted = ([px, py]: Flat, [sx, sy] = [1, 1]): Flat => [
    next.middle[0] + (px - base.middle[0]) * sx,
    next.middle[1] + (py - base.middle[1]) * sy,
  ]
  return {
    ...standing,
    base: { ...next, rim: base.rim.map((point) => shifted(point, [x, y])) },
    name: name && { ...name, corners: name.corners.map((corner) => shifted(corner)) as NameFact["corners"] },
  }
}

/** The same with its name larger, somewhere else or in another direction. */
export function withName(
  standing: StandingFact,
  change: Partial<Pick<NameFact, "at_mm" | "turn" | "letter_mm">>,
): StandingFact {
  const { base, name } = standing
  if (!base || !name) return standing
  const next = { ...name, ...change }
  const [from, scale] = [middleOf(name.corners), next.letter_mm / name.letter_mm]
  const angle = ((next.turn - name.turn) * Math.PI) / 180
  const [cos, sin] = [scale * Math.cos(angle), scale * Math.sin(angle)]
  const to = [0, 1].map((i) => from[i] + next.at_mm[i] - name.at_mm[i])
  const corners = name.corners.map(([x, y]) => {
    const [right, back] = [x - from[0], y - from[1]]
    return [to[0] + cos * right - sin * back, to[1] + sin * right + cos * back]
  }) as NameFact["corners"]
  return { ...standing, name: { ...next, length_mm: name.length_mm * scale, corners } }
}
