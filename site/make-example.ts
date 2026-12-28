/**
 * Makes the example of the project page out of a project of the app, small enough for a phone:
 *
 *   MINIATURIST_HOME=<folder> miniaturist new Yuki penguin.jpg
 *   MINIATURIST_HOME=<folder> miniaturist drafts yuki
 *   MINIATURIST_HOME=<folder> miniaturist finish 3 --colours
 *   MINIATURIST_HOME=<folder> miniaturist base --font round
 *   MINIATURIST_HOME=<folder> node site/make-example.ts yuki 45 black,white,pink
 *
 * The number is the height in mm. The filaments may be left out: then the app chooses them. The program does the rest here as anybody could: repair, base, name and colours. Afterwards
 * `npm run site:pictures` in `web` draws the pictures for browsers without 3D. The photo has to be free to use: it becomes public.
 */
import { execFileSync } from "node:child_process"
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { gzipSync } from "node:zlib"

// @ts-expect-error It comes without types.
import { MeshoptSimplifier } from "../web/node_modules/three/examples/jsm/libs/meshopt_simplifier.module.js"
import type { Answer, Operations, ProjectFacts } from "../web/src/engine"
import { readMesh } from "../web/src/stage/mesh.ts"
import type { Example } from "./example"
import { pack } from "./packed.ts"

/** How far the surface may move when it gets fewer triangles, in mm. The app itself measures to 0.2 mm. */
const MOVES = 0.005
/** Longest side of the photo in pixels. */
const PHOTO = 1800

const [project, height, filaments] = process.argv.slice(2)
if (!project || !Number(height)) throw new Error("Name a project and a height in mm.")
const folder = join(import.meta.dirname, "example")
const engine = JSON.parse(readFileSync(join(process.env.MINIATURIST_HOME!, ".engine.json"), "utf8"))

async function ask(path: string, body?: object): Promise<Response> {
  const headers = { Authorization: `Bearer ${engine.key}`, "Content-Type": "application/json" }
  const reply = await fetch(engine.address + path, { method: body ? "POST" : "GET", headers, body: JSON.stringify(body) })
  if (!reply.ok) throw new Error(`${path}: ${reply.status} ${await reply.text()}`)
  return reply
}

async function run<O extends keyof Operations>(operation: O, input: Omit<Operations[O], "project">): Promise<ProjectFacts> {
  const call = (operation: string, input: object) =>
    ask("/api/run", { operation, input, by: { kind: "person" }, patience: 60 }).then((it) => it.json() as Promise<Answer>)
  let answer = await call(operation, { ...input, project })
  while (answer.work && !answer.failed) answer = await call("wait", { work: answer.work })
  if (answer.failed) throw new Error(answer.text)
  return (await call("get_project", { project })).data as ProjectFacts
}

const load = async (path: string) => (await ask(`/api/projects/${project}/${path}`)).arrayBuffer()

/** Writes a figure with as few triangles as `MOVES` allows. `each` is the number of bytes for the colour of a point. */
async function write(name: string, path: string, colours?: { path: string; each: 1 | 3 }) {
  const { positions, triangles } = readMesh(await load(path))
  const points = colours ? new Uint8Array(await load(colours.path)) : null
  const count = positions.length / 3
  // A filament is another one or not, and a colour is more or less another one. Borders between them have to stay.
  const kinds = colours?.each === 1 ? 4 : 3
  const looks = new Float32Array(kinds * count)
  points?.forEach((value, i) => (colours!.each === 1 ? (looks[kinds * i + value] = 1) : (looks[i] = value / 255)))
  const weights = Array(kinds).fill(points ? 1 : 0)
  const [fewer] = MeshoptSimplifier.simplifyWithAttributes(
    triangles, positions, 3, looks, kinds, weights, null, 0, MOVES, ["ErrorAbsolute"],
  )
  const packed = gzipSync(pack(positions, fewer, points, colours?.each), { level: 9 })
  writeFileSync(join(folder, `${name}.bin`), packed)
  console.log(`${name}: ${triangles.length / 3} triangles, now ${fewer.length / 3} in ${Math.round(packed.length / 1000)} kB`)
}

await MeshoptSimplifier.ready

const plain = await run("change_settings", { height_mm: Number(height), method: "filament-0.4" })
const [photo] = plain.photos
const match = plain.photo_match && "photos" in plain.photo_match ? plain.photo_match.photos[0] : null
if (!match?.camera || match.differences.length > 0) throw new Error("The page can only show a photo that matches.")
const problems = plain.print_check!.problems.filter((it) => it.problem === "thin_leg" || it.problem === "thin_part")
if (problems[0]?.problem !== "thin_leg") throw new Error("No thin leg to repair at this height. Try a smaller one.")
await write("subject", `figures/${plain.figure}/subject`)
await write("weak", `figures/${plain.figure}/finished`)

const repaired = await run("repair", { action: "fix" })
await write("repaired", `figures/${repaired.figure}/finished`)

const name = plain.name
await run("set_base", { name })
await run("set_colours", { figure: "photo", full: false })
const few = await run("set_colours", { filaments: filaments?.split(",") ?? [] })
await write("few", `figures/${few.figure}/fine`, { path: `figures/${few.figure}/colours/${few.colours!.id}`, each: 1 })

await run("set_colours", { figure: "photo", full: true })
const full = await run("repair", { action: "fix" })
await write("full", `figures/${full.figure}/fine`, { path: `figures/${full.figure}/colours/${full.colours!.id}`, each: 3 })
for (const { print_check } of [repaired, few, full]) {
  if (!print_check?.passed || print_check.warnings > 0) throw new Error("The page says that nothing is left to repair.")
}

// The photo as the engine shows it, which has no notes of the camera any more, but smaller.
const trial = mkdtempSync(join(tmpdir(), "miniaturist-"))
writeFileSync(join(trial, "photo.jpg"), new Uint8Array(await load(`photos/${photo.id}`)))
const smaller = ["-Z", String(PHOTO), "-s", "formatOptions", "55", join(trial, "photo.jpg")]
execFileSync("sips", [...smaller, "--out", join(folder, "photo.jpg")], { stdio: "ignore" })
rmSync(trial, { recursive: true })
writeFileSync(join(folder, "outline.png"), new Uint8Array(await load(`photos/${photo.id}/cut-out`)))

const topOf = ({ print_check, standing }: ProjectFacts) => print_check!.base_top_mm + standing!.name!.relief_mm
const example: Example = {
  height_mm: plain.recipe.height_mm,
  photo: {
    size_px: photo.size_px,
    subject_px: photo.subjects[0].box_px,
    camera: match.camera,
    error_mm: match.measurement_error_mm,
  },
  check: {
    base_top_mm: plain.print_check!.base_top_mm,
    accuracy_mm: plain.print_check!.accuracy_mm,
    problems,
    thinnest_after_mm: repaired.print_check!.thinnest_leg!.diameter_mm,
  },
  name_top_mm: topOf(few),
  few: { filaments: few.colours!.filaments, base: few.colours!.base!, cost: few.colours!.cost! },
  full: { base: full.colours!.full!.base!.colour },
  from_photo: few.colours!.from_photo!,
}
writeFileSync(join(folder, "example.json"), JSON.stringify(example, null, 2) + "\n")
