import { useCallback, useEffect, useMemo, useState } from "react"

import { load } from "@/api"
import type { Colour, PlaceFact, ProjectFacts } from "@/engine"
import type { Scene } from "@/project/scene"
import type { Place } from "@/stage"

/** A place on the figure that a person has tapped to give it another colour. */
export interface Spot {
  at: Place
  /** The whole marking that lies there gets the colour. Null until the page knows how large that is. */
  isWhole: boolean | null
  /** How large the dot is across if it isn't the whole marking. */
  sizeMm: number
  /** Nobody has given it a colour since the last choice, so the figure still shows what would get one. */
  isOpen: boolean
  /** 1 for each point of the marking that lies there. */
  marking: Uint8Array<ArrayBuffer> | null
  /** The filament that is there now, counted from 0. */
  filament: number | null
  /** What a hand has done exactly there, if it is a dot. */
  dot: PlaceFact | null
}

export interface Spots {
  spot: Spot | null
  openSpot: (at: Place | null) => void
  adjustSpot: (change: Partial<Pick<Spot, "isWhole" | "sizeMm" | "isOpen">>) => void
}

interface Held {
  at: Place
  isWhole?: boolean | null
  sizeMm: number
  isOpen: boolean
}

/** The size of an eye. */
const EYE_MM = 1.5
/** A tap in a marking that covers more than this share of the figure means only the place. */
const LARGE = 0.1
/** The place comes back from the engine a little rounded. */
const SAME_MM = 0.1

/** The markings of a figure: what a tap can give another colour as a whole. */
interface Markings {
  /** How much of the figure each of them covers. */
  shares: Float32Array
  /** The marking of each point of the fine surface. */
  points: Uint16Array
}

/** Base and name have no marking. */
const NONE = 65535

export function readMarkings(bytes: ArrayBuffer): Markings {
  const count = new Uint32Array(bytes, 0, 1)[0]
  return { shares: new Float32Array(bytes, 4, count), points: new Uint16Array(bytes, 4 + 4 * count) }
}

/** The point of the figure itself next to a place. */
export function nearest(positions: Float32Array, points: Uint16Array, [x, y, z]: Place): number {
  let [best, least] = [-1, Infinity]
  for (let i = 0; i < points.length; i++) {
    if (points[i] === NONE) continue
    const far = (positions[3 * i] - x) ** 2 + (positions[3 * i + 1] - y) ** 2 + (positions[3 * i + 2] - z) ** 2
    if (far < least) [best, least] = [i, far]
  }
  return best
}

/** The place that a person has tapped in step 4, with what lies there. */
export function useSpot(
  { project, figure, colours, chosen_colours }: ProjectFacts,
  scene: Scene | null,
  isHere: boolean,
  fail: (error: unknown) => void,
): Spots {
  const [held, setHeld] = useState<Held | null>(null)
  const [markings, setMarkings] = useState<{ path: string; is: Markings | null } | null>(null)
  const { figure: source } = chosen_colours
  const isFull = !!colours?.full
  const from = typeof source === "string" ? source : `photo-${source.photo}`
  const path = `${project}/figures/${figure}/markings/${from}`
  const isAsked = !!held && !isFull && source !== "one"
  useEffect(() => {
    if (!isAsked || markings?.path === path) return
    let isOver = false
    load(path)
      .then(async (reply) => (reply ? readMarkings(await reply.arrayBuffer()) : null))
      .catch((error: unknown) => {
        if (!isOver) fail(error)
        return null
      })
      .then((is) => isOver || setMarkings({ path, is }))
    return () => void (isOver = true)
  }, [isAsked, path])
  useEffect(() => setHeld(null), [isHere, path])

  const shown = scene?.view === "figure" && scene.figure === figure ? scene : null
  const [mesh, dye] = [shown?.mesh, shown?.dye]
  const known = markings?.path === path ? markings.is : null
  const at = held?.at
  const there = useMemo(() => {
    if (!at || !known || known.points.length * 3 !== mesh?.positions.length) return null
    const point = nearest(mesh.positions, known.points, at)
    const number = known.points[point]
    const marking = new Uint8Array(known.points.map((it) => (it === number ? 1 : 0)))
    return { point, share: known.shares[number], marking }
  }, [mesh, known, at])

  const isReady = !isAsked || markings?.path === path
  const isWhole = isFull || (isReady && !there) ? false : (held?.isWhole ?? (there ? there.share <= LARGE : null))
  const openSpot = useCallback((at: Place | null) => setHeld(at && { at, sizeMm: EYE_MM, isOpen: true }), [])
  const adjustSpot: Spots["adjustSpot"] = useCallback((change) => setHeld((held) => held && { ...held, ...change }), [])
  if (!held || source === "one") return { spot: null, openSpot, adjustSpot }
  const dot = colours?.places.findLast(({ at, size_mm }) => at && size_mm !== null && isNear(at, held.at)) ?? null
  const filament = (there && dye?.points?.[there.point]) ?? null
  return { spot: { ...held, isWhole, marking: there?.marking ?? null, filament, dot }, openSpot, adjustSpot }
}

const isNear = (a: Place, b: Place) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]) < SAME_MM

/** The colour that a place has now. In full colour, only a dot has a single one. */
export const colourAt = ({ filament, dot }: Spot, { colours }: ProjectFacts): Colour | null =>
  colours?.full ? (dot?.colour.colour ?? null) : (colours?.filaments[filament ?? -1]?.colour?.colour ?? null)
