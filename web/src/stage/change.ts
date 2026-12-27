import type { Mesh } from "./mesh"

/** Fewer common points than this share, and it is another figure: turned, of another size or from another model. */
const LEAST_COMMON = 0.02

/** Rounding can move this share of the points apart if a whole figure went up or down. */
const ROUNDED = 0.01

/**
 * How many mm higher a figure stands after a change. Its lowest point always stands at the same depth in the base, so
 * cutting its underside or thickening its feet moves all of it. Undefined if there is nothing to compare: the two don't
 * have one body in common, or they are the same above the base, as after another name.
 *
 * A figure never moves sideways on its base. So two points above each other are most often the same point, and the
 * most frequent difference in height is the answer. `baseBefore` and `baseAfter` are the upper sides of both bases.
 */
export function rise(before: Mesh, after: Mesh, baseBefore = 0, baseAfter = baseBefore): number | undefined {
  // Thousandths of a mm. A figure is at most 300 mm high, so both numbers fit into one.
  const column = (p: Float32Array, i: number) => Math.round(p[i] * 1000) * 2 ** 24 + Math.round(p[i + 1] * 1000)
  const old = before.positions
  const heights = new Map<number, number>()
  for (let i = 0; i < old.length; i += 3) {
    if (old[i + 2] > baseBefore + 0.01) heights.set(column(old, i), old[i + 2])
  }
  const now = after.positions
  const votes = new Map<number, number>()
  let [best, most, points] = [0, 0, 0]
  for (let i = 0; i < now.length; i += 3) {
    if (now[i + 2] <= baseAfter + 0.01) continue
    points++
    const height = heights.get(column(now, i))
    if (height === undefined) continue
    const by = Math.round((now[i + 2] - height) * 1000)
    const count = (votes.get(by) ?? 0) + 1
    votes.set(by, count)
    if (count > most) [best, most] = [by, count]
  }
  const others = Math.max(heights.size, points) - most
  const isSame = others <= (best === 0 ? 0 : ROUNDED * points)
  return isSame || most < LEAST_COMMON * heights.size ? undefined : best / 1000
}
