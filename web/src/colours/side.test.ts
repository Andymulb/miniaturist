import { expect, test } from "vitest"

import { isBesidePhoto } from "./side"

test("only what lies far beside the photo's side counts as a guess", () => {
  // From the viewer's side, from the front where the head is, and from above.
  const flank: [number, number, number] = [0, -1, 0]
  expect(isBesidePhoto({ turn: 0, tilt: 12 }, flank)).toBe(false)
  expect(isBesidePhoto({ turn: 55, tilt: 0 }, flank)).toBe(false)
  expect(isBesidePhoto({ turn: 65, tilt: 0 }, flank)).toBe(true)
  expect(isBesidePhoto({ turn: 180, tilt: 12 }, flank)).toBe(true)
  expect(isBesidePhoto({ turn: 0, tilt: 90 }, flank)).toBe(true)
  expect(isBesidePhoto({ turn: 90, tilt: 12 }, [1, 0, 0])).toBe(false)
  expect(isBesidePhoto({ turn: 270, tilt: 12 }, [1, 0, 0])).toBe(true)
})
