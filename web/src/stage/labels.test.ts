import { expect, test } from "vitest"

import { labelSides } from "./labels"

const ROOM = { width: 400, height: 300 }
const ring = (x: number, y: number) => ({ x, y, radius: 12, label: { width: 50, height: 20 } })

test("a label stands on the right if there is room", () => {
  expect(labelSides([ring(100, 100), ring(380, 100), ring(100, 200)], ROOM)).toEqual(["right", "left", "right"])
})

test("labels don't cover other rings or labels", () => {
  expect(labelSides([ring(100, 100), ring(130, 100)], ROOM)).toEqual(["left", "right"])
  expect(labelSides([ring(100, 100), ring(100, 112)], ROOM)).toEqual(["right", "left"])
  const crowd = Array.from({ length: 5 }, () => ring(100, 100))
  expect(labelSides(crowd, ROOM)).toEqual(["right", "left", "above", "below", "none"])
})

test("a label stays where it was as long as it can", () => {
  expect(labelSides([{ ...ring(100, 100), last: "below" }], ROOM)).toEqual(["below"])
  expect(labelSides([{ ...ring(100, 280), last: "below" }], ROOM)).toEqual(["right"])
})

test("a ring without words keeps no label away", () => {
  const silent = { ...ring(130, 100), radius: 0, label: { width: 0, height: 0 } }
  expect(labelSides([silent, ring(100, 100)], ROOM)).toEqual(["none", "left"])
  expect(labelSides([{ ...silent, x: 200 }, ring(230, 100)], ROOM)).toEqual(["none", "right"])
})
