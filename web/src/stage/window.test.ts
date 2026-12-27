import { expect, test } from "vitest"

import { betweenWindows, closeUp, fitted, zoomed, type Window2D } from "./window"

const [size, room] = [
  { width: 3000, height: 2000 },
  { width: 1000, height: 800 },
]
const seen = ({ scale, x, y }: Window2D, place: [number, number]) => [place[0] * scale + x, place[1] * scale + y]

test("at first, all of a picture can be seen in the middle", () => {
  const at = fitted(size, room)
  expect(seen(at, [1500, 1000])).toEqual([500, 400])
  expect(seen(at, [0, 0])[0]).toBeGreaterThanOrEqual(32)
  expect(seen(at, [0, 0])[1]).toBeGreaterThanOrEqual(64)
})

test("a close-up has its place in the middle and is never smaller than the whole", () => {
  const near = closeUp([600, 1500], 100, size, room)
  expect(near.scale).toBeGreaterThan(fitted(size, room).scale)
  expect(seen(near, [600, 1500])).toEqual([500, 400])
  expect(closeUp([600, 1500], 9000, size, room).scale).toBe(fitted(size, room).scale)
})

test("what is under the mouse stays there", () => {
  const before = fitted(size, room)
  const place: [number, number] = [(200 - before.x) / before.scale, (300 - before.y) / before.scale]
  const [x, y] = seen(zoomed(before, 200, 300, 3, size, room), place)
  expect(x).toBeCloseTo(200)
  expect(y).toBeCloseTo(300)
})

test("a flight begins and ends where it should", () => {
  const [from, to] = [fitted(size, room), closeUp([600, 1500], 100, size, room)]
  for (const [share, wanted] of [
    [0, from],
    [1, to],
  ] as const) {
    const at = betweenWindows(from, to, share, room)
    for (const key of ["scale", "x", "y"] as const) expect(at[key]).toBeCloseTo(wanted[key])
  }
  const moved = { ...from, x: from.x + 100 }
  expect(betweenWindows(from, moved, 0.5, room).x).toBeCloseTo(from.x + 50)
})
