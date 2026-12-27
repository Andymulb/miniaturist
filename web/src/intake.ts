import { addressOf, go } from "@/address"
import { BadFile, Failed, upload, type FileFault } from "@/api"

/** A file on its way into the app. */
export interface FileLine {
  name: string
  state: "waiting" | "ready" | FileFault
}

export const isBad = ({ state }: FileLine) => state !== "waiting" && state !== "ready"

/**
 * Hands files to the engine and calls `use` with their paths there, and with the files that they are. Whatever can't be
 * used is left out and gets its reason in a line of its own; the rest goes on without it. `onLines` hears of every step.
 */
export async function takeIn(
  files: File[],
  use: (paths: string[], taken: File[]) => Promise<unknown>,
  onLines: (lines: FileLine[]) => void,
  send = upload,
): Promise<void> {
  const lines = files.map(({ name }): FileLine => ({ name, state: "waiting" }))
  const note = (i: number, state: FileLine["state"]) => {
    lines[i] = { ...lines[i], state }
    onLines([...lines])
  }
  onLines([...lines])
  for (;;) {
    // Two files can have the same name, but not the same path.
    const sent = new Map<string, number>()
    for (const [i, file] of files.entries()) {
      if (isBad(lines[i])) continue
      try {
        sent.set(await send(file), i)
        note(i, "ready")
      } catch (error) {
        if (!(error instanceof BadFile)) throw error
        note(i, error.fault)
      }
    }
    if (sent.size === 0) return
    try {
      const taken = [...sent.values()].map((i) => files[i])
      await use([...sent.keys()], taken)
      return
    } catch (error) {
      // Only an operation reads a file to its end. It takes all files or none, and uses them up either way.
      const why = error instanceof Failed ? error.why : undefined
      const damaged = why?.refusal === "unreadable" ? sent.get(why.file) : undefined
      if (damaged === undefined) throw error
      note(damaged, "damaged")
    }
  }
}

/** Files for a new figure that somebody has chosen on the page of another one. The start page takes them. */
let chosen: File[] = []
export function bringToStart(files: File[]) {
  chosen = files
  go(addressOf())
}
export const takeChosen = () => chosen.splice(0)

const MODEL = /\.(ply|stl|obj|glb|3mf)$/i

/** What a new figure is called until somebody gives it a name: like its 3D model, or else like its first photo. */
export function nameFor(files: { name: string }[]): string {
  const { name } = files.find(({ name }) => MODEL.test(name)) ?? files[0]
  const stem = name
    .normalize("NFC")
    .replace(/\.[^.]+$/, "")
    .trim()
  return [...stem].slice(0, 60).join("") || name
}
