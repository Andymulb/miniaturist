import { Vector3 } from "three"
import { expect, test } from "vitest"

import { letterWay, nameBox, plate, type Around } from "./preview"

const from: Around = {
  // prettier-ignore
  base: { rim: [[40, 0], [0, 20], [-40, 0], [0, -20]], thickness_mm: 4 },
  // prettier-ignore
  name: { corners: [[-10, -15], [10, -15], [10, -10], [-10, -10]], relief_mm: 0.8 },
}

test("the letters go where the name goes", () => {
  // Twice as large, read from the right, on a thicker base and higher.
  // prettier-ignore
  const to: Around = {
    base: { ...from.base!, thickness_mm: 6 },
    name: { corners: [[20, -20], [20, 20], [10, 20], [10, -20]], relief_mm: 1.6 },
  }
  const way = letterWay(from, to)!
  const goes = (...place: [number, number, number]) => new Vector3(...place).applyMatrix4(way).toArray()
  for (const [i, part] of goes(-10, -15, 4).entries()) expect(part).toBeCloseTo([20, -20, 6][i])
  for (const [i, part] of goes(10, -10, 4.8).entries()) expect(part).toBeCloseTo([10, 20, 7.6][i])
  expect(letterWay({ ...from, name: null }, to)).toBeNull()
  expect(nameBox({ ...from, base: null })).toBeNull()
})

test("a base is closed above and below its rounded edge, and nothing of it reaches out", () => {
  const { position } = plate(from.base!).attributes
  const heights = Array.from({ length: position.count }, (_, i) => position.getZ(i))
  expect([Math.min(...heights), Math.max(...heights)]).toEqual([0, 4])
  for (let i = 0; i < position.count; i++) expect(Math.abs(position.getX(i))).toBeLessThanOrEqual(40)
})
