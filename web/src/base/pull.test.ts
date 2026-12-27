import { expect, test } from "vitest"

import type { StandingFact } from "@/engine"
import { direction } from "@/parts/direction"
import { facts } from "@/testing"
import { handlesOf, isInside, nameAt, pulled } from "./pull"

/** An oval base with its middle at 10, 5, and a name in front that reads from there. */
const standing: StandingFact = {
  ...facts().standing!,
  base: {
    length_mm: 80,
    middle: [10, 5],
    rim: [[50, 5], [10, 25], [-30, 5], [10, -15]], // prettier-ignore
    thickness_mm: 4,
    width_mm: 40,
  },
  name: {
    at_mm: [0, -12],
    corners: [[0, -10], [20, -10], [20, -4], [0, -4]], // prettier-ignore
    is_covered: false,
    length_mm: 20,
    letter_mm: 5,
    over_mm: 0,
    relief_mm: 0.8,
    smallest_letter_mm: 4.5,
    turn: 0,
  },
}
const { base } = facts().recipe
const pull = (...[handle, from, to, recipe = base]: [Parameters<typeof pulled>[0], ...any[]]) => {
  const { input, guess } = pulled(handle, from, to, standing, recipe)!
  return { input, now: guess(standing) }
}

test("a base goes where the hand goes, and back to its own place when it comes near", () => {
  const { input, now } = pull("base", [0, 0], [6.3, -2.1])
  expect(input).toEqual({ move_mm: [6.5, -2] })
  expect(now.base!.middle).toEqual([16.5, 3])
  expect(now.base!.rim[0]).toEqual([56.5, 3])
  // The name goes along.
  expect(now.name!.corners[0]).toEqual([6.5, -12])
  expect(pull("base", [0, 0], [-5, 1], { ...base, move_mm: [5.5, -2] }).input).toEqual({ move_mm: [0, 0] })
})

test("the handles of a base change its size evenly on both sides", () => {
  const { input, now } = pull("length", [50, 5], [55, 9])
  expect(input).toEqual({ length_mm: 90 })
  expect(now.base).toMatchObject({ length_mm: 90, width_mm: 40, middle: [10, 5] })
  expect(now.base!.rim[0]).toEqual([55, 5])
  expect(pull("-width", [10, -15], [12, -20]).input).toEqual({ width_mm: 50 })
  expect(pull("-length", [-30, 5], [100, 5]).input).toEqual({ length_mm: 10 })
  // All of them change the diameter of a round one.
  const round = pull("-width", [10, -35], [10, -40], { ...base, shape: "round" })
  expect(round.input).toEqual({ length_mm: 90 })
})

test("a name keeps its direction while it moves, and its place while it turns", () => {
  // It is only told as turned if it is.
  expect(pull("name", [0, 0], [3, 4]).input).toEqual({ name_at_mm: [3, -8] })
  expect(nameAt([3, -8], 90, base)).toEqual({ name_at_mm: [3, -8], name_turn: 90 })
  expect(nameAt([3, -8], 90, { ...base, name_turn: 90 })).toEqual({ name_at_mm: [3, -8] })
  // Its middle is at 10, -7, and the handle on its left.
  const { input, now } = pull("turn", [-5, -7], [10, -22])
  expect(input).toEqual({ name_at_mm: [0, -12], name_turn: 90 })
  expect(now.name!.corners[0].map(Math.round)).toEqual([13, -17])
  // Nearly straight is straight.
  expect(pull("turn", [-5, -7], [-5, -8]).input).toMatchObject({ name_turn: 0 })
  expect(pull("turn", [-5, -7], [-4, -12]).input).toMatchObject({ name_turn: 20 })
})

test("a name gets larger around its middle, but never too small to be printed", () => {
  const { input, now } = pull("size", [22, -7], [27, -7])
  expect(input).toEqual({ letter_mm: 7.5 })
  expect(now.name).toMatchObject({ length_mm: 30, letter_mm: 7.5 })
  expect(now.name!.corners[1]).toEqual([25, -11.5])
  expect(pull("size", [22, -7], [10, -7]).input).toEqual({ letter_mm: 4.5 })
})

test("only what is open has handles", () => {
  const spots = (part: string, now = standing) => [...handlesOf(now, part, false).keys()]
  expect(spots("stand")).toEqual([])
  expect(spots("base")).toEqual(["length", "-width", "-length", "width"])
  expect(spots("name")).toEqual(["size", "turn"])
  expect(spots("name", { ...standing, name: null })).toEqual([])
  expect(spots("base", { ...standing, base: null, name: null })).toEqual([])
})

test("directions are the same after a whole turn", () => {
  expect([0, 180, -180, 270, -270, 540].map(direction)).toEqual([0, 180, 180, -90, 90, 180])
  expect(isInside([10, 5], standing.base!.rim)).toBe(true)
  expect(isInside([45, 20], standing.base!.rim)).toBe(false)
})
