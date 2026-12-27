import type { Doing, DraftFact, Progress } from "@/engine"
import type { Texts } from "@/texts"

/** So many are made at a time, and so many are seen side by side with the photo. */
export const ROUND = 3

/** A place for a draft: one that is there, or one that will be. */
export interface Tile {
  number: number
  /** Null until it is made. */
  draft: DraftFact | null
}

/** All drafts, those that are there and those that are still being made, in pages of three. */
export function pagesOf(drafts: DraftFact[], progress: Progress | null): Tile[][] {
  const tiles: Tile[] = drafts.map((draft) => ({ number: draft.number, draft }))
  const { draft: now, last_draft: last } = progress ?? {}
  for (let number = now ?? 1; number <= (last ?? 0); number++) {
    // For a moment, one that is just finished counts as being made.
    if (!drafts.some((draft) => draft.number === number)) tiles.push({ number, draft: null })
  }
  tiles.sort((a, b) => a.number - b.number)
  return Array.from({ length: Math.ceil(tiles.length / ROUND) }, (_, i) => tiles.slice(ROUND * i, ROUND * (i + 1)))
}

/** The page to see as long as nobody wants another: the one with the draft that is being made, or the last one. */
export function newestPage(pages: Tile[][], progress: Progress | null): number {
  const now = pages.findIndex((tiles) => tiles.some(({ number, draft }) => !draft && number === progress?.draft))
  return now < 0 ? pages.length - 1 : now
}

/** What work is busy with, with the number of the draft if it is about one. */
export function doingWords(doing: Doing | "sending", progress: Progress | null, t: Texts): string {
  const { draft, last_draft } = progress ?? {}
  if (doing === "drafting" && draft && last_draft) return t.drafts.making(draft, last_draft)
  if (doing === "finishing" && draft) return t.drafts.finishing(draft)
  return t.common.work[doing]
}

/** How much has been loaded, how long the rest takes as far as anybody knows, and that nobody has to wait for it. */
export function howFar(doing: Doing | "sending", { done, of, seconds_left }: Progress, t: Texts): string {
  return [
    doing === "loading_ai_model" && t.drafts.loaded(t.gigabytes(done), t.gigabytes(of)),
    seconds_left !== null && t.drafts.left(t.minutes(seconds_left)),
    t.drafts.canClose,
  ]
    .filter(Boolean)
    .join(" ")
}
