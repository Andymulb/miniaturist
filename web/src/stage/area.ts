import type { Place } from "./mesh"

/** Where a repair works: full up to half of the reach, then fading out towards it. */
export interface Area {
  at: Place
  /** Radius in mm. */
  reach: number
  /** How strongly it is shown, from 0 to 1. For "smooth" the strength of the repair, else 1. */
  strength?: number
  /** The area ends sharply, like a dot of colour. */
  isEven?: boolean
  /** Upper side of the base in mm. A repair never changes the base. */
  baseTop?: number
}

/** How strong a repair is at a distance from its middle, from 1 to 0. The engine's own formula, `Area::strength`. */
export function falloff(distance: number, reach: number): number {
  const outwards = Math.min(Math.max((2 * distance) / reach - 1, 0), 1)
  return 1 - outwards * outwards * (3 - 2 * outwards)
}

/** The same for the graphics card, whose `smoothstep` is that formula. */
export const FALLOFF = "float falloff(float d, float reach) { return 1.0 - smoothstep(0.5 * reach, reach, d); }"
