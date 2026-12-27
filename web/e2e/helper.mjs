// Stands in for the helper process, which makes 3D models from photos: it says the same and leaves the same files, but every
// 3D model is the made-up animal. It knows no photos and no network. See `App.pretendAi` in app.ts.

import { copyFileSync, existsSync, mkdirSync, readFileSync, truncateSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { createInterface } from "node:readline"

const [folder, sizes] = [process.argv[2], JSON.parse(process.argv[3])]
const say = (said) => console.log(JSON.stringify(said))
const file = (name) => join(folder, name)

/** As long as there is a file "hold", nothing goes on. With a file "trouble", it ends with that. */
async function step(done, of) {
  say({ did: { done, of } })
  while (existsSync(file("hold"))) await new Promise((resolve) => setTimeout(resolve, 20))
  if (existsSync(file("trouble"))) {
    say({ failed: JSON.parse(readFileSync(file("trouble"), "utf8")) })
    process.exit()
  }
}

async function carryOut({ model, task }) {
  if (task.load) {
    const wanted = task.load.files.map((name) => [name, sizes[name]])
    const of = wanted.reduce((sum, [, size]) => sum + size, 0)
    await step(Math.round(0.4 * of), of)
    mkdirSync(model, { recursive: true })
    for (const [name, size] of wanted) {
      // They only look as large as the real ones.
      writeFileSync(join(model, name), "")
      truncateSync(join(model, name), size)
    }
    return
  }
  const { seed, draft, origin, into } = task.draft ?? task.finish ?? task.colour
  await step(0, 4)
  await step(1, 4)
  mkdirSync(into, { recursive: true })
  // Only the second draft has a tail.
  const number = seed ?? JSON.parse(readFileSync(draft ?? origin, "utf8")).seed
  const shape = number === 2 ? "whole" : "stub"
  copyFileSync(file(task.colour ? `${shape}-coloured.ply` : `${shape}.ply`), join(into, "model.ply"))
  if (!task.colour) writeFileSync(join(into, seed ? "draft.json" : "model.origin"), JSON.stringify({ seed: number }))
}

const lines = createInterface({ input: process.stdin })
lines.on("close", () => process.exit(1))
lines.once("line", async (line) => {
  say("begins")
  await carryOut(JSON.parse(line))
  say("finished")
  process.exit()
})
