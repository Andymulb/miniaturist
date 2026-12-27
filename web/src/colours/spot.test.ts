import { expect, test } from "vitest"

import { nearest, readMarkings } from "./spot"

test("a tap finds the marking next to it, and never the base", () => {
  // Two markings over three points, and one point of the base.
  const bytes = new ArrayBuffer(4 + 2 * 4 + 4 * 2)
  new Uint32Array(bytes, 0, 1)[0] = 2
  new Float32Array(bytes, 4, 2).set([0.75, 0.25])
  new Uint16Array(bytes, 12, 4).set([0, 0, 1, 65535])
  const { shares, points } = readMarkings(bytes)
  expect([...shares]).toEqual([0.75, 0.25])
  const positions = new Float32Array([0, 0, 10, 0, 0, 20, 0, 0, 30, 0, 0, 40])
  expect(points[nearest(positions, points, [1, 0, 27])]).toBe(1)
  expect(points[nearest(positions, points, [0, 0, 41])]).toBe(1)
  expect(points[nearest(positions, points, [0, 0, 11])]).toBe(0)
})
