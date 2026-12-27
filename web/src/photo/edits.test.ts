import { expect, test } from "vitest"

import { cropTo, hasMostOf, inForce, isChanged, subjectsOnly, type Edit } from "./edits"

const stroke: Edit = { edit: "stroke", adds: true, width: 9, points: [[1, 1]] }
const subject = (number: number, adds: boolean): Edit => ({ edit: "subject", number, adds })

test("a new start forgets what came before, and can be taken back itself", () => {
  const edits: Edit[] = [stroke, { edit: "start_again" }, subject(1, false)]
  expect(inForce(edits)).toEqual([subject(1, false)])
  expect(inForce(edits.slice(0, 2))).toEqual([])
  expect(inForce(edits.slice(0, 1))).toEqual([stroke])
})

test("whoever only picks subjects gets their own cut-outs, not a painted one", () => {
  const start = { subjects: [1, 2] }
  expect(subjectsOnly(start, [subject(1, false), subject(3, true)])).toEqual([2, 3])
  expect(subjectsOnly(start, [subject(1, false), stroke])).toBeNull()
  expect(subjectsOnly({ file: "a.png" }, [subject(1, true)])).toBeNull()
})

test("in and out again is no change", () => {
  const start = { subjects: [1, 2] }
  expect(isChanged(start, [])).toBe(false)
  expect(isChanged(start, [subject(1, false)])).toBe(true)
  expect(isChanged(start, [subject(1, false), subject(1, true)])).toBe(false)
  expect(isChanged(start, [stroke])).toBe(true)
  expect(isChanged(start, [stroke, { edit: "start_again" }])).toBe(false)
  expect(isChanged({ file: "a.png" }, [])).toBe(false)
  expect(isChanged({ file: "a.png" }, [subject(1, true)])).toBe(true)
})

test("a subject counts as in while most of it is", () => {
  const grey = (until: number) => ({
    width: 100,
    height: 40,
    values: Uint8Array.from({ length: 4000 }, (_, i) => (i % 100 < until ? 255 : 0)),
  })
  expect(hasMostOf(grey(60), grey(100))).toBe(true)
  expect(hasMostOf(grey(40), grey(100))).toBe(false)
  expect(hasMostOf(grey(0), grey(0))).toBe(false)
})

test("a square shows the whole subject in its middle", () => {
  const { width, height, left, top } = cropTo([100, 200, 400, 200], [1100, 880])
  // The square is 440 pixels wide.
  expect([width, height, left, top].map((share) => Math.round(Number.parseFloat(share)))).toEqual([250, 200, -18, -18])
})
