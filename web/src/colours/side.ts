import { towards, type Eye } from "@/stage/camera"
import type { Place } from "@/stage/mesh"

/** Farther beside the photo's side than this, in degrees, one mostly sees what the photo doesn't show. As in the engine. */
const BESIDE = 60

/** Whether most of what somebody sees of the figure is a guess. `photo` is the direction from which the photo shows it. */
export function isBesidePhoto(side: Pick<Eye, "turn" | "tilt">, photo: Place): boolean {
  const cosine = towards(side).reduce((sum, value, i) => sum + value * photo[i], 0)
  return cosine < Math.cos((BESIDE * Math.PI) / 180)
}
