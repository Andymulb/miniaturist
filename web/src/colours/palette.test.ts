import { expect, test } from "vitest"

import { USUAL_COLOURS, type ColourName, type ColoursFact, type PlaceFact, type ProjectFacts } from "@/engine"
import { facts } from "@/testing"
import { coloursOf, isRoomFor, paletteOf } from "./palette"

const named = (name: ColourName) => ({ colour: USUAL_COLOURS[name], name, number: 1 })

/** A figure whose print needs these filaments. The first ones of them are its own. */
function having(names: ColourName[], ofFigure: number, chosen: Partial<ProjectFacts["chosen_colours"]> = {}) {
  const colours: ColoursFact = {
    ...facts().colours!,
    figure: Array.from({ length: ofFigure }, (_, i) => i + 1),
    base: 1,
    name: names.length,
    filaments: names.map((name) => ({ colour: named(name), share: null, shown: named(name).colour })),
  }
  return facts({ colours, chosen_colours: { ...facts().chosen_colours, figure: "model", ...chosen } })
}

test("a print has room for four colours", () => {
  const { red, white, black, brown, beige } = USUAL_COLOURS
  const three = having(["brown", "beige", "white"], 3)
  expect(isRoomFor(red, "figure", three, { chosen: [brown, beige, white] })).toBe(true)
  const four = having(["brown", "beige", "white", "black"], 3, { name: black })
  expect(isRoomFor(red, "figure", four, { chosen: [brown, beige, white] })).toBe(false)
  // The colour of the name is there already.
  expect(isRoomFor(black, "figure", four, { chosen: [brown, beige, white] })).toBe(true)
  // The name gives up its own for another one, but the base has none to give up.
  expect(isRoomFor(red, "name", four)).toBe(true)
  expect(isRoomFor(red, "base", four)).toBe(false)
  expect(isRoomFor(black, "base", four)).toBe(true)
  // A colour that was just taken out makes room, even if the base had it by itself.
  expect(isRoomFor(red, "figure", four, { chosen: [beige, white] })).toBe(true)
})

test("a place by hand takes room, but its colour isn't one that the figure chose", () => {
  const { red, white, brown, beige } = USUAL_COLOURS
  const eye: PlaceFact = { at: [0, 0, 60], size_mm: 1.5, colour: named("black"), filament: 4 }
  const four = having(["brown", "beige", "white", "black"], 3)
  four.colours!.places = [eye]
  // Else the next click in the grid would send it as a filament for the whole figure.
  expect(coloursOf(four.colours)).toEqual([brown, beige, white])
  expect(isRoomFor(red, "figure", four, { chosen: [brown, beige, white] })).toBe(false)
  expect(isRoomFor(red, "figure", four, { chosen: [beige, white] })).toBe(true)
  expect(isRoomFor(red, "place", four)).toBe(false)
  // The eye itself gives up its own for another one.
  expect(isRoomFor(red, "place", four, { but: eye })).toBe(true)
  expect(isRoomFor(red, "base", four)).toBe(false)
})

test("a figure keeps colours that the person doesn't have", () => {
  const own = { ...having(["brown", "red"], 2), own_filaments: [named("white"), named("red")] }
  expect(paletteOf(own).map(({ name }) => name)).toEqual(["white", "red", "brown"])
  // A print service has its own filaments.
  const recipe = { ...own.recipe, method: "print-service" as const }
  expect(paletteOf({ ...own, recipe })).toHaveLength(16)
})

test("a filament that no area gets stays chosen", () => {
  const { red, brown, beige } = USUAL_COLOURS
  const two = having(["brown", "beige"], 2)
  two.colours!.unused = [named("red")]
  expect(coloursOf(two.colours)).toEqual([brown, beige, red])
})
