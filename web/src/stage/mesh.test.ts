import { expect, test } from "vitest"

import { carried, readMesh, type Place } from "./mesh"
import { bytesOf, pointsOnly } from "./shapes"

const POINTS: Place[] = [
  [0, 0, 0],
  [40, 0, 0],
  [0, -20, 0],
  [0, 0, 70],
]
const TRIANGLES: Place[] = [
  [0, 2, 1],
  [0, 1, 3],
  [0, 3, 2],
  [1, 2, 3],
]

test("reads a figure without copying it", () => {
  const bytes = bytesOf(POINTS, TRIANGLES)
  const mesh = readMesh(bytes)
  expect(mesh.positions.buffer).toBe(bytes)
  expect([...mesh.positions.slice(3, 6)]).toEqual([40, 0, 0])
  expect([...mesh.normals.slice(12, 16)]).toEqual([0, 0, 32767, 0])
  expect([...mesh.triangles.slice(9)]).toEqual([1, 2, 3])
  expect(mesh.colors).toBeNull()
  expect([mesh.low, mesh.high]).toEqual([
    [0, -20, 0],
    [40, 0, 70],
  ])
})

test("reads the colours of a raw model", () => {
  const colors: Place[] = [
    [1, 2, 3],
    [4, 5, 6],
    [7, 8, 9],
    [250, 251, 252],
  ]
  const mesh = readMesh(bytesOf(POINTS, TRIANGLES, colors))
  expect([...mesh.colors!.slice(12)]).toEqual([250, 251, 252, 255])
  expect([...mesh.triangles.slice(0, 3)]).toEqual([0, 2, 1])
})

test("refuses what isn't whole", () => {
  expect(() => readMesh(bytesOf(POINTS, TRIANGLES).slice(0, -4))).toThrow("complete")
  expect(() => readMesh(new ArrayBuffer(3))).toThrow("mesh")
})

test("a place goes with its surface, and away with it", () => {
  const moved = (by: number) => pointsOnly(POINTS.map(([x, y, z]) => [x + by, y, z]))
  const before = moved(0)
  expect(carried([40, 0, 0], before, moved(0.5))).toEqual([40.5, 0, 0])
  expect(carried([40, 0, 0], before, moved(2))).toBeNull()
  // In the middle of a triangle that nobody has changed, far from every corner.
  expect(carried([15, -5, 0], before, moved(0))).toEqual([15, -5, 0])
})
