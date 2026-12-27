import type { ProjectFacts, Up } from "@/engine"

/**
 * What changes when the person says that the side `up` is up. Nothing if it was before: only a figure that couldn't be set
 * flat on its feet then leans on purpose.
 */
export function uprightWith(up: Up, { recipe, notes }: ProjectFacts) {
  if (up !== recipe.placement.up) return { up }
  return notes.some(({ note }) => note === "not_levelled") ? { level: false } : null
}
