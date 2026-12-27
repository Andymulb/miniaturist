import { expect, test } from "vitest"

import type { ColourName, ColoursFact, Cost } from "@/engine"
import { english, facts, german } from "@/testing"
import { costWords, guessWords, isColoured, lackWords, lineWords, listWords, lookOf } from "./words"

const having = (...names: (ColourName | null)[]): ColoursFact => ({
  ...facts().colours!,
  filaments: names.map((name, i) => ({
    colour: name && { colour: "#262626", name, number: names.slice(0, i + 1).filter((it) => it === name).length },
    share: null,
    shown: "#262626",
  })),
})
const languages = [english, german]

test("the filaments stand in a list, and in one word for a closed step", () => {
  const all = [having(null), having("black"), having(null, "black"), having("brown", "brown", "white")]
  expect(all.map((it) => listWords(it, english))).toEqual([
    "any colour",
    "Black",
    "1\u00a0any colour, 2\u00a0Black",
    "1\u00a0Brown, 2\u00a0Brown 2, 3\u00a0White",
  ])
  expect(all.map((it) => lineWords(it, german))).toEqual(["Eine beliebige Farbe", "Schwarz", "2 Farben", "3 Farben"])
  expect(lineWords(null, english)).toBe("Any one colour")
  expect(all.map(isColoured)).toEqual([false, true, true, true])
  const [several] = [having("brown", "black")]
  several.filaments.forEach((it, i) => (it.share = [0.866, 0.134][i]))
  expect(listWords(several, english, true)).toBe("1\u00a0Brown\u00a087\u00a0%, 2\u00a0Black\u00a013\u00a0%")
  several.filaments[1].share = 0.002
  expect(listWords(several, english, true)).toContain("2\u00a0Black\u00a0<\u00a01\u00a0%")
  // Only the base has it.
  several.filaments[1].share = 0
  expect(listWords(several, english, true)).toBe("1\u00a0Brown\u00a087\u00a0%, 2\u00a0Black")
  several.filaments[1].share = 0.134
  expect(listWords(several, german, true)).toBe("1\u00a0Braun\u00a087\u00a0%, 2\u00a0Schwarz\u00a013\u00a0%")
})

test("whoever chooses a colour learns if the print has another one", () => {
  const colours = having("brown", "black")
  colours.name = 2
  const told = (change: Partial<ColoursFact>, name: string | null = null) =>
    languages.flatMap((t) => lackWords({ colours: { ...colours, ...change }, chosen_colours: { ...facts().chosen_colours, name } }, t))
  expect(told({})).toEqual([])
  expect(told({}, "#262626")).toEqual([])
  const pink = { colour: "#E88BA8", name: "pink" as const, number: 1 }
  expect(told({ unused: [pink] })).toEqual([
    "Chosen, but no area gets it: Pink.",
    "Gewählt, aber keine Fläche bekommt es: Rosa.",
  ])
  const instead = told({}, "#E88BA8")
  expect(instead[0]).toMatch(/^The print has no room for one of the chosen colours\./)
  const place = { at: null, colour: pink, filament: 1, size_mm: 2 }
  expect(told({ places: [place] })).toEqual(instead)
  // Nobody has counted yet.
  expect(told({ places: [{ ...place, filament: null }], filaments: [] }, "#E88BA8")).toEqual([])
})

test("a figure in full colour says where it has its colours from", () => {
  const colour = (name: ColourName) => ({ colour: "#262626", name, number: 1 })
  const full: ColoursFact = {
    ...having(),
    all_from: "model",
    full: { base: colour("light_grey"), name: null },
  }
  expect(languages.map((t) => listWords(full, t))).toEqual([
    "As in the 3D model, base light grey",
    "Wie im 3D-Modell, Sockel Hellgrau",
  ])
  expect(lineWords(full, german)).toBe("Vollfarbe")
  expect(isColoured(full)).toBe(true)
})

test("the cost is told in minutes, or in whole hours with the filament", () => {
  const told = (cost: Cost) => languages.map((t) => costWords(cost, t))
  expect(told({ changes: 6, minutes: 10 })).toEqual([
    "About 6 filament changes: roughly 10 minutes more.",
    "Etwa 6 Filamentwechsel: grob 10 Minuten mehr.",
  ])
  expect(told({ changes: 1, minutes: 5 })[0]).toBe("About 1 filament change: roughly 5 minutes more.")
  expect(told({ changes: 450, minutes: 780, grams: 160 })).toEqual([
    "About 450 filament changes: roughly 13 hours and 160\u00a0g more.",
    "Etwa 450 Filamentwechsel: grob 13 Stunden und 160\u00a0g mehr.",
  ])
})

test("only colours without the tone of the photo can be too dark", () => {
  const told = (shows: number | null, is_matched: boolean) =>
    languages.map((t) => guessWords({ photo: "photo-1", shows, from: null, is_matched }, t))
  expect(told(null, false).map((words) => /too dark|zu dunkel/.test(words))).toEqual([true, true])
  expect(told(null, true)).toEqual([
    "The app couldn’t find the side that the photo shows. So all colours are a guess.",
    "Die App hat die Seite nicht gefunden, die das Foto zeigt. Deshalb sind alle Farben geraten.",
  ])
  expect(told(0.4, true)[0]).toContain("40\u00a0% of the figure, and the colours there are matched to it.")
  expect(told(0.4, false)[0]).not.toContain("matched")
})

test("colours and print method together make a look", () => {
  const { chosen_colours, recipe } = facts()
  const look = (figure: "one" | "model", method: "filament-0.2" | "print-service") =>
    lookOf({ chosen_colours: { ...chosen_colours, figure }, recipe: { ...recipe, method } })
  expect([look("one", "filament-0.2"), look("one", "print-service")]).toEqual(["one", "one"])
  expect([look("model", "filament-0.2"), look("model", "print-service")]).toEqual(["few", "full"])
})
