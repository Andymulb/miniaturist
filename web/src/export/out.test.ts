import { expect, test } from "vitest"

import type { Scene } from "@/project/scene"
import { facts } from "@/testing"
import { filesOf, kindsFor, seenFigure } from "./out"

const figure = (id: string) => ({ view: "figure", figure: id }) as Scene

test("what goes out is the figure on the screen, even if there is a newer one", () => {
  expect(seenFigure({ facts: facts({ figure: "f2" }), scene: figure("f1") })).toBe("f1")
  expect(seenFigure({ facts: facts({ figure: "f2" }), scene: { view: "raw" } as Scene })).toBe("f2")
  expect(seenFigure({ facts: facts({ figure: null }), scene: null })).toBeUndefined()
})

test("three files have the same name", () => {
  const names = filesOf("/a/rex/export/Rex v2.3mf-2-not-passed.3mf").map(({ name }) => name)
  expect(names).toEqual(["3mf", "stl", "png"].map((kind) => `Rex v2.3mf-2-not-passed.${kind}`))
})

test("a print service that prints in colour gets a ZIP", () => {
  const colourful = facts().colours!
  colourful.filaments.push({ colour: null, share: 0.1, shown: "#262626" })
  const recipe = { ...facts().recipe, method: "print-service" as const }
  expect(kindsFor(facts({ recipe }))[0]).toBe("3mf")
  expect(kindsFor(facts({ colours: colourful }))[0]).toBe("3mf")
  expect(kindsFor(facts({ recipe, colours: colourful }))[0]).toBe("zip")
  expect(filesOf("/a/Luna.zip").map(({ name }) => name)).toEqual(["Luna.zip", "Luna.stl", "Luna.png"])
})
