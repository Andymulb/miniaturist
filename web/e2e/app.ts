import { execFileSync, spawn } from "node:child_process"
import {
  chmodSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { createInterface } from "node:readline"

import { test as base, type Page } from "@playwright/test"

import { animal, animalFromAi, photo } from "./animal"

/** The finished program with the page inside: `npm run build`, then `cargo build --release`. */
const PROGRAM = join(process.env.CARGO_TARGET_DIR ?? join(import.meta.dirname, "../../target"), "release/miniaturist")

/** Drops files on a page, as from another window. */
export async function drop(page: Page, ...files: string[]) {
  const cdp = await page.context().newCDPSession(page)
  const data = { items: [], files, dragOperationsMask: 1 }
  for (const type of ["dragEnter", "dragOver", "drop"] as const) {
    await cdp.send("Input.dispatchDragEvent", { type, x: 700, y: 400, data })
  }
}

/** The real program with a folder of its own, and a page of it in the browser. */
export class App {
  private folder = mkdtempSync(join(tmpdir(), "miniaturist-"))
  private env = {
    ...process.env,
    MINIATURIST_HOME: join(this.folder, "home"),
    BROWSER: join(this.folder, "browser"),
    // It isn't there, and no test loads the real one.
    MINIATURIST_MODEL: join(this.folder, "model"),
    // Else macOS would ask on the screen whether the program may listen to the network.
    MINIATURIST_NETWORK_ADDRESS: "127.0.0.1",
  }
  readonly page: Page

  constructor(page: Page) {
    this.page = page
    // Instead of a browser: it only keeps the address that the program wants to show.
    writeFileSync(this.env.BROWSER, `#!/bin/sh\nprintf %s "$1" > "${join(this.folder, "address")}"\n`)
    chmodSync(this.env.BROWSER, 0o700)
  }

  /** Path of a file in the program's folder. */
  home = (...path: string[]) => join(this.env.MINIATURIST_HOME, ...path)

  save(name: string, content: Buffer | string): string {
    writeFileSync(join(this.folder, name), content)
    return join(this.folder, name)
  }

  /** Runs a command as in the terminal. */
  run = (...words: string[]) => execFileSync(this.program, words, { env: this.env, encoding: "utf8" })
  private program = PROGRAM

  /**
   * Puts `helper.mjs` in the place of the helper process. The engine starts its own file again for that. So it begins at an
   * address that leads to the program, and afterwards a script lies there. Its time has to stay, or it would look like an update.
   */
  pretendAi() {
    const [address, script] = [join(this.folder, "miniaturist"), join(this.folder, "script")]
    symlinkSync(PROGRAM, address)
    this.program = address
    this.run("list")
    const source = readFileSync(join(import.meta.dirname, "../../crates/generate/src/files.rs"), "utf8")
    const files = [...source.matchAll(/^    name: "(.+)",$[^}]*?^    size: ([\d_]+),$/gm)]
      .map(([, name, size]) => [name, Number(size.replaceAll("_", ""))])
    const sizes = JSON.stringify(Object.fromEntries(files))
    const helper = `"${process.execPath}" "${join(import.meta.dirname, "helper.mjs")}" "${this.folder}" '${sizes}'`
    writeFileSync(script, `#!/bin/sh\n[ "$1" = helper ] && exec ${helper}\nexec "${PROGRAM}" "$@"\n`)
    chmodSync(script, 0o700)
    const { mtime } = statSync(PROGRAM)
    utimesSync(script, mtime, mtime)
    renameSync(script, address)
    for (const [name, tail] of [["whole", true], ["stub", false]] as const) {
      this.save(`${name}.ply`, animalFromAi({ tail }))
      this.save(`${name}-coloured.ply`, animalFromAi({ tail, isColoured: true }))
    }
  }

  /** The stand-in stops where it is until `letGo`. */
  hold = () => this.save("hold", "")
  letGo = () => rmSync(join(this.folder, "hold"))
  /** What the stand-in says instead of a result, until it is null. */
  trouble(kind: string | null) {
    if (kind) this.save("trouble", JSON.stringify({ kind, text: "nothing" }))
    else rmSync(join(this.folder, "trouble"))
  }

  /** Opens the page as a person does, with a ticket in its address. */
  async open(at = "") {
    this.run("open")
    // The slicer of whoever runs the tests stays closed.
    await this.page.addInitScript(() => localStorage.setItem("slicer", "off"))
    await this.page.goto(readFileSync(join(this.folder, "address"), "utf8"))
    await this.page.getByRole("button", { name: /^(Menu|Menü)$/ }).waitFor()
    if (at) await this.page.evaluate((at) => (location.hash = at), at)
  }

  drop = (...files: string[]) => drop(this.page, ...files)

  /** Ends the engine without a warning. */
  kill() {
    process.kill(JSON.parse(readFileSync(this.home(".engine.json"), "utf8")).process, "SIGKILL")
  }

  /** An AI agent that talks to the program over MCP. It is called "Claude Code". */
  async agent() {
    const child = spawn(PROGRAM, ["mcp"], { env: this.env, stdio: ["pipe", "pipe", "inherit"] })
    this.ends.push(() => child.kill())
    const waiting = new Map<number, (reply: any) => void>()
    createInterface({ input: child.stdout }).on("line", (line) => {
      const reply = JSON.parse(line)
      waiting.get(reply.id)?.(reply)
    })
    const send = (message: object) => child.stdin.write(JSON.stringify({ jsonrpc: "2.0", ...message }) + "\n")
    const ask = (method: string, params: object) =>
      new Promise<any>((resolve) => {
        const id = waiting.size + 1
        waiting.set(id, resolve)
        send({ id, method, params })
      })
    const clientInfo = { name: "claude-code", title: "Claude Code", version: "1" }
    await ask("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo })
    send({ method: "notifications/initialized" })
    return async (tool: string, input: object): Promise<string> => {
      const { result } = await ask("tools/call", { name: tool, arguments: input })
      return result.content.map(({ text }: { text?: string }) => text ?? "").join("\n")
    }
  }

  private ends: (() => void)[] = []
  end() {
    for (const end of this.ends) end()
    try {
      this.run("stop")
    } finally {
      rmSync(this.folder, { recursive: true })
    }
  }
}

interface Given {
  app: App
  /** Paths of the made-up animal without and with its tail, of one with short front legs, of one with a thin ear, and of a
   * photo of it. */
  files: { stub: string; whole: string; short: string; eared: string; photo: string }
  /** A page on which a project called "Luna" is open: the whole animal and its photo. */
  luna: Page
}

export const test = base.extend<Given>({
  app: async ({ page }, use) => {
    const app = new App(page)
    await use(app)
    app.end()
  },
  files: async ({ app, browser }, use) => {
    const stub = app.save("Luna.stl", animal({ tail: false }))
    const whole = app.save("Luna with tail.stl", animal({ tail: true }))
    const short = app.save("Short.stl", animal({ tail: true, isShort: true }))
    const eared = app.save("Eared.stl", animal({ tail: true, hasEar: true }))
    await use({ stub, whole, short, eared, photo: app.save("Luna.png", await photo(browser)) })
  },
  luna: async ({ app, files }, use) => {
    app.run("new", "Luna", files.whole, files.photo)
    await app.open("#/luna")
    await use(app.page)
  },
})
export { expect } from "@playwright/test"
