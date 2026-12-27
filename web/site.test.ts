import { readFileSync } from "node:fs"
import { gunzipSync } from "node:zlib"

import { expect, test } from "vitest"

import { formats } from "@/texts/formats"

import facts from "../site/example/example.json"
import { pack, unpack } from "../site/packed"

const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8")
const pages = { en: read("site/index.html"), de: read("site/de/index.html") }
const buffer = (bytes: Uint8Array) => bytes.slice().buffer as ArrayBuffer

test("both languages have the same parts", () => {
  const parts = (html: string) =>
    [...html.replace(/<nav[\s\S]*?<\/nav>/, "").matchAll(/<(\w+)|(?:class|data-\w+|id)="([^"]*)"/g)]
      .map(([, tag, name]) => tag ?? name)
      .filter((name) => !["Copied", "Kopiert"].includes(name) && !/Arrow keys|Pfeiltasten/.test(name))
  expect(parts(pages.de)).toEqual(parts(pages.en))
})

test.each([
  ["en", "en-GB"],
  ["de", "de"],
] as const)("the numbers in the text are those of the example (%s)", (language, locale) => {
  const { mm, percent, number } = formats(locale)
  const text = pages[language].replaceAll("&nbsp;", "\u00a0")
  const { photo, check, from_photo, height_mm, few } = facts
  const thin = check.problems.map((problem) => problem.diameter_mm).sort()
  for (const said of [
    mm(height_mm),
    mm(photo.error_mm),
    `±${mm(check.accuracy_mm)}`,
    mm(check.thinnest_after_mm),
    mm(thin[1]),
    number(thin[0]),
    percent(from_photo.shows!),
    String(few.cost.changes),
  ]) {
    expect(text).toContain(said)
  }
  expect(thin).toHaveLength(2)
  expect(few.filaments).toHaveLength(3)
})

test("the line that installs is that of the README", () => {
  const line = read("README.md").match(/^curl .+$/m)![0]
  expect(pages.en).toContain(line)
  expect(pages.de).toContain(line)
})

test("a packed figure keeps its shape and its colours", () => {
  // A pyramid, 10 mm high.
  const positions = [0, 0, 0, 10, 0, 0, 10, 10, 0, 0, 10, 0, 5, 5, 10]
  const triangles = [0, 2, 1, 0, 3, 2, 0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4]
  const { mesh, points } = unpack(
    buffer(pack(new Float32Array(positions), new Uint32Array(triangles), new Uint8Array([1, 2, 3, 4, 5]), 1)),
  )
  // The points come in another order, so this compares corner by corner.
  const corner = (list: ArrayLike<number>, i: number) => [0, 1, 2].map((axis) => Math.round(list[3 * i + axis]))
  const sides = (list: ArrayLike<number>, of: ArrayLike<number>, colour: (i: number) => number) =>
    Array.from({ length: of.length / 3 }, (_, side) =>
      [0, 1, 2].map((k) => [...corner(list, of[3 * side + k]), colour(of[3 * side + k])].join()).sort().join(" "),
    ).sort()
  expect(sides(mesh.positions, mesh.triangles, (i) => points![i])).toEqual(sides(positions, triangles, (i) => i + 1))
  expect([...mesh.low, ...mesh.high].map(Math.round)).toEqual([0, 0, 0, 10, 10, 10])
})

test.each(["subject", "weak", "repaired", "few", "full"])("%s of the example is whole", (name) => {
  const { mesh } = unpack(buffer(gunzipSync(readFileSync(new URL(`../site/example/${name}.bin`, import.meta.url)))))
  const height = mesh.high[2] - mesh.low[2] - (name === "subject" ? 0 : facts.check.base_top_mm)
  // On its base, the figure stands about a millimetre deep.
  expect(Math.abs(height - facts.height_mm)).toBeLessThan(1.5)
})
