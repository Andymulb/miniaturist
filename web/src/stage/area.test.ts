import { expect, test } from "vitest"

import { falloff } from "./area"

test("a repair fades out like in the engine", () => {
  // The same numbers as in the engine's test `strength_fades_to_nothing_at_the_rim`.
  expect([0, 1, 1.5, 2, 9].map((distance) => falloff(distance, 2))).toEqual([1, 1, 0.5, 0, 0])
  // And in between: o = 0.5 at 0.75 of the reach is the middle, o = 0.25 is 1 - 0.0625 * 2.5.
  expect(falloff(1.25, 2)).toBeCloseTo(0.84375)
})
