import { expect, test } from "vitest"

import { outlines, type Grey } from "./outline"

/** A disc with a rim that fades out over `soft` pixels to the right of its middle and over one pixel elsewhere. */
function disc(soft: number, middle = 50): Grey {
  const [width, height] = [100, 100]
  const values = Uint8Array.from({ length: width * height }, (_, i) => {
    const [x, y] = [(i % width) + 0.5 - middle, Math.floor(i / width) + 0.5 - 50]
    const width_ = x > 0 ? soft : 1
    return 255 * Math.min(Math.max((30 - Math.hypot(x, y)) / width_ + 0.5, 0), 1)
  })
  return { width, height, values }
}

const radii = (points: Float32Array) =>
  Array.from({ length: points.length / 2 }, (_, i) => Math.hypot(points[2 * i] - 50, points[2 * i + 1] - 50))

test("draws one closed line around a disc, finer than a pixel", () => {
  const lines = outlines(disc(1))
  expect(lines).toHaveLength(1)
  const { points } = lines[0]
  expect([...points.slice(0, 2)]).toEqual([...points.slice(-2)])
  for (const radius of radii(points)) expect(Math.abs(radius - 30)).toBeLessThan(0.1)
})

test("a hole has a line of its own, and so has a shape at the border", () => {
  const grey = disc(1)
  for (let i = 0; i < 100; i++) grey.values[50 * 100 + 30 + (i % 10) + 100 * Math.floor(i / 10)] = 0
  expect(outlines(grey)).toHaveLength(2)
  const [cut] = outlines(disc(1, 10))
  expect(Math.min(...cut.points.filter((_, i) => i % 2 === 0))).toBeGreaterThanOrEqual(0)
  expect([...cut.points.slice(0, 2)]).toEqual([...cut.points.slice(-2)])
})

test("a rim that fades out slowly is unsure", () => {
  expect(outlines(disc(1), 3).map((line) => line.sure)).toEqual([true])
  const lines = outlines(disc(24), 3)
  expect(lines.map((line) => line.sure).toSorted()).toEqual([false, true])
  const middle = lines.find((line) => !line.sure)!.points
  const xs = middle.filter((_, i) => i % 2 === 0)
  expect(xs.reduce((sum, x) => sum + x) / xs.length).toBeGreaterThan(60)
})
