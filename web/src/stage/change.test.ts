import { expect, test } from "vitest"

import { rise } from "./change"
import type { Place } from "./mesh"
import { pointsOnly } from "./shapes"

/** Points all over a ball that stands on a base with its upper side at 4 mm. */
const ball = Array.from({ length: 2000 }, (_, i): Place => {
  const [height, turn] = [1 - (2 * i + 1) / 2000, i * 2.39996]
  const radius = Math.sqrt(1 - height * height)
  return [20 * radius * Math.cos(turn), 20 * radius * Math.sin(turn), 24.5 + 20 * height]
})
const base: Place[] = [
  [-15, -15, 0],
  [15, -15, 0],
  [15, 15, 4],
  [-15, 15, 4],
]
const lifted = (points: Place[], by: number) => points.map(([x, y, z]): Place => [x, y, z + by])

test("a figure stays at its height if its underside does", () => {
  const thicker = ball.map((point, i): Place => (i < 300 ? [point[0] * 1.03, point[1] * 1.03, point[2]] : point))
  expect(rise(pointsOnly([...base, ...ball]), pointsOnly([...base, ...thicker]), 4)).toBe(0)
})

test("a figure sinks when its underside is cut off", () => {
  const cut = lifted(
    ball.filter(([, , z]) => z > 6),
    -1.5,
  )
  expect(rise(pointsOnly([...base, ...ball]), pointsOnly([...base, ...cut]), 4)).toBeCloseTo(-1.5)
})

test("a thicker base lifts it", () => {
  const high = base.map(([x, y, z]): Place => [x, y, z * 1.5])
  const cut = lifted(ball.slice(0, 1800), 2)
  expect(rise(pointsOnly([...base, ...ball]), pointsOnly([...high, ...cut]), 4, 6)).toBeCloseTo(2)
})

test("a change of the base alone is none of the figure", () => {
  const high = base.map(([x, y, z]): Place => [x, y, z * 1.5])
  expect(rise(pointsOnly([...base, ...ball]), pointsOnly([...high, ...lifted(ball, 2)]), 4, 6)).toBeUndefined()
  expect(rise(pointsOnly([...base, ...ball]), pointsOnly([...base, [0, -15, 2], ...ball]), 4)).toBeUndefined()
  // But one hole that was closed is one.
  expect(rise(pointsOnly([...base, ...ball]), pointsOnly([...base, ...ball, [0, 0, 20]]), 4)).toBe(0)
})

test("another size or a turn has nothing in common", () => {
  const larger = ball.map((point) => point.map((value) => value * 1.1) as Place)
  const turned = ball.map(([x, y, z]): Place => [-y, x, z])
  for (const other of [larger, turned]) expect(rise(pointsOnly(ball), pointsOnly(other), 4)).toBeUndefined()
})
