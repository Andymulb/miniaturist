import type { CutOut, Subject } from "@/engine"
import type { Grey } from "@/stage"

/** A step in correcting a cut-out. "Undo stroke" takes back the last one. */
export type Edit =
  /** The width and the points are in pixels of the cut-out. */
  | { edit: "stroke"; adds: boolean; width: number; points: [number, number][] }
  /** A found subject, in or out as a whole. */
  | { edit: "subject"; adds: boolean; number: number }
  | { edit: "start_again" }

/** The edits that count: whatever came before a new start doesn't. */
export const inForce = (edits: Edit[]) =>
  edits
    .slice(edits.findLastIndex(({ edit }) => edit === "start_again") + 1)
    .filter((edit) => edit.edit !== "start_again")

/** The subjects of a cut-out that has nothing else in it. Null as soon as somebody has painted. */
export function subjectsOnly(start: CutOut, edits: Edit[]): number[] | null {
  if (!("subjects" in start)) return null
  const numbers = new Set(start.subjects)
  for (const edit of inForce(edits)) {
    if (edit.edit === "stroke") return null
    if (edit.adds) numbers.add(edit.number)
    else numbers.delete(edit.number)
  }
  return [...numbers].toSorted((a, b) => a - b)
}

/** Whether there is anything to save. */
export function isChanged(start: CutOut, edits: Edit[]): boolean {
  const [before, after] = [subjectsOnly(start, []), subjectsOnly(start, edits)]
  return after ? String(before) !== String(after) : inForce(edits).length > 0
}

/** Whether most of a subject belongs to a cut-out of the same size. One pixel of 16 is enough to tell. */
export function hasMostOf(cutOut: Grey, subject: Grey): boolean {
  let [all, both] = [0, 0]
  for (let y = 0; y < subject.height; y += 4) {
    for (let i = y * subject.width; i < (y + 1) * subject.width; i += 4) {
      if (subject.values[i] < 128) continue
      all++
      if (cutOut.values[i] > 127) both++
    }
  }
  return both > all / 2
}

/** Where a picture lies, in shares of its width and height, so that a square shows one subject. */
export function cropTo([left, top, width, height]: Subject["box_px"], [across, down]: [number, number]) {
  // A little of what is around it helps to find it in the photo.
  const side = 1.1 * Math.max(width, height)
  const share = (value: number) => `${(100 * value) / side}%`
  return {
    width: share(across),
    height: share(down),
    left: share(side / 2 - left - width / 2),
    top: share(side / 2 - top - height / 2),
  }
}
