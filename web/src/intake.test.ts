import { expect, test } from "vitest"

import { BadFile, Failed } from "./api"
import { nameFor, takeIn, type FileLine } from "./intake"

const files = (...names: string[]) => names.map((name) => new File(["x"], name))

/** What became of files that arrive as "/in/<name>", or as "/in/<name> 2" if there is one with this name already. */
async function taken(names: string[], use: Parameters<typeof takeIn>[1], wrong: string[] = []) {
  let lines: FileLine[] = []
  const all = files(...names)
  const send = async (file: File) => {
    const { name } = file
    if (wrong.includes(name)) throw new BadFile("wrong")
    return `/in/${name}${all.findIndex((it) => it.name === name) === all.indexOf(file) ? "" : " 2"}`
  }
  await takeIn(all, use, (now) => (lines = now), send)
  return lines.map(({ name, state }) => `${name}: ${state}`)
}

test("wrong files are left out, and the rest goes on", async () => {
  const used: string[][] = []
  let name = ""
  const use = async (paths: string[], taken: File[]) => {
    used.push(paths)
    name = nameFor(taken)
  }
  const lines = await taken(["notes.txt", "rex.ply", "luna.jpg"], use, ["notes.txt", "rex.ply"])
  // A figure isn't called after a file that it hasn't got.
  expect(name).toBe("luna")
  expect(lines).toEqual(["notes.txt: wrong", "rex.ply: wrong", "luna.jpg: ready"])
  expect(used).toEqual([["/in/luna.jpg"]])
})

test("a damaged file is only noticed when it is used, and the others are sent again", async () => {
  const used: string[][] = []
  const lines = await taken(["luna.ply", "luna.jpg"], async (paths) => {
    used.push(paths)
    if (paths.includes("/in/luna.jpg")) throw new Failed({ refusal: "unreadable", file: "/in/luna.jpg" }, "")
  })
  expect(lines).toEqual(["luna.ply: ready", "luna.jpg: damaged"])
  expect(used).toEqual([["/in/luna.ply", "/in/luna.jpg"], ["/in/luna.ply"]])
})

test("of two files with the same name, only the damaged one is left out", async () => {
  const lines = await taken(["IMG_1.jpg", "IMG_1.jpg"], async (paths) => {
    if (paths.includes("/in/IMG_1.jpg 2")) throw new Failed({ refusal: "unreadable", file: "/in/IMG_1.jpg 2" }, "")
  })
  expect(lines).toEqual(["IMG_1.jpg: ready", "IMG_1.jpg: damaged"])
})

test("nothing happens without a file that can be used", async () => {
  const lines = await taken(["notes.txt"], () => Promise.reject(new Error("used")), ["notes.txt"])
  expect(lines).toEqual(["notes.txt: wrong"])
})

test("any other failure goes to whoever asked", async () => {
  const full = new Failed({ refusal: "cant_save" }, "The disk is full.")
  await expect(taken(["luna.ply"], () => Promise.reject(full))).rejects.toBe(full)
})

test("a figure is called like its model", () => {
  expect(nameFor(files("IMG_2044.jpg", "Luna.glb"))).toBe("Luna")
  expect(nameFor(files("Bello 2.jpg"))).toBe("Bello 2")
  expect(nameFor(files(".ply"))).toBe(".ply")
  expect(nameFor(files(`${"a".repeat(80)}.stl`))).toHaveLength(60)
})
