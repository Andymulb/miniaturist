import { expect, test } from "vitest"

import { moved, wayTo, type Pose } from "./pose"

const upright: Pose = { tip_lengthwise: 0, tip_sideways: 0, turn: 0, sink_mm: 1 }
const go = (from: Pose, to: Pose, place: number[], way: number[] | null = null) =>
  moved(wayTo(from, to, way, [10, 0, 4])!, place).map((value) => Math.round(1000 * value) / 1000 || 0)

test("a figure turns around the middle of its base", () => {
  expect(go(upright, { ...upright, turn: 90 }, [30, 0, 50])).toEqual([10, 20, 50])
})

test("tipping lowers the right end, or the side that faces the viewer", () => {
  expect(go(upright, { ...upright, tip_lengthwise: 90 }, [30, 0, 4])).toEqual([10, 0, -16])
  expect(go(upright, { ...upright, tip_sideways: 90 }, [10, -5, 4])).toEqual([10, 0, -1])
  // It tips along its own length, whichever way it is turned.
  const turned = { ...upright, turn: 90 }
  expect(go(turned, { ...turned, tip_lengthwise: 90 }, [10, 20, 4])).toEqual([10, 0, -16])
})

test("deeper is lower, and one way goes on where the last one ended", () => {
  const deep = { ...upright, sink_mm: 2.5 }
  expect(go(upright, deep, [0, 0, 10])).toEqual([0, 0, 8.5])
  const way = wayTo(upright, deep, null, [10, 0, 4])
  expect(go(deep, { ...deep, turn: 90 }, [30, 0, 50], way!)).toEqual([10, 20, 48.5])
  expect(wayTo(deep, deep, way, [0, 0, 0])).toBe(way)
})
