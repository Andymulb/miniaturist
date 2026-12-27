import { expect, test } from "vitest"

import type { Mesh } from "@/stage"
import { after, type FigureScene } from "./scene"

const figure = (figure: string, baseTop: number): FigureScene => ({
  view: "figure",
  figure,
  mesh: {} as Mesh,
  baseTop,
  standing: null,
  before: null,
  colours: null,
  dye: null,
  isPale: false,
})

/** Whether the second of two figures is shown in red and blue. */
function isCompared(first: FigureScene, second: FigureScene): boolean {
  const { scene } = after(after({ scene: null, lastFigure: null }, "figure", first), "figure", second)
  return scene?.view === "figure" && scene.before !== null
}

test("red and blue compare a figure with the one before, unless a base came or went", () => {
  expect(isCompared(figure("a", 4), figure("b", 4))).toBe(true)
  expect(isCompared(figure("a", 4), figure("b", 6))).toBe(true)
  expect(isCompared(figure("a", 0), figure("b", 0))).toBe(true)
  expect(isCompared(figure("a", 4), figure("a", 4))).toBe(false)
  // The feet are thicker on a base.
  expect(isCompared(figure("a", 4), figure("b", 0))).toBe(false)
  expect(isCompared(figure("a", 0), figure("b", 4))).toBe(false)
})

test("a figure keeps its colours until the next ones are counted", () => {
  const [first, pale] = [{ ...figure("a", 4), colours: "1" }, { ...figure("a", 4), colours: "2", isPale: true }]
  const shown = after({ scene: null, lastFigure: null }, "figure", first)
  expect(after(shown, "figure", pale)).toEqual(shown)
  expect(after(shown, "figure", { ...pale, isPale: false }).scene).toMatchObject({ colours: "2" })
  // It is better than an empty mat.
  expect(after({ scene: null, lastFigure: null }, "figure", pale).scene).toMatchObject({ colours: "2" })
})
