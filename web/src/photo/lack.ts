import type { Grey } from "@/stage"

/** What a photo lacks for a good figure: it cuts off a part of the subject, or the subject is too small in it. */
export type Lack = "cut_off" | "small"

/** So much of the subject's length lies at an edge if more than a foot touches it. */
const GOOD_PART = 0.1

/** With fewer pixels, the comparison and the AI model see too little. README.md says so, too. */
const SHORTEST_PX = 250

/** Looks for it in a cut-out of any size. Its photo is `width` pixels wide. */
export function lackOf({ width: w, height: h, values }: Grey, width: number): Lack | null {
  const isIn = (x: number, y: number) => values[y * w + x] > 127
  let [left, right, top, bottom] = [w, -1, h, -1]
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (!isIn(x, y)) continue
      left = Math.min(left, x)
      right = Math.max(right, x)
      top = Math.min(top, y)
      bottom = y
    }
  }
  const length = Math.max(right - left, bottom - top) + 1
  if (length <= 0) return null
  const [columns, rows] = [w, h].map((count) => Array.from({ length: count }, (_, i) => i))
  const atEdges = [
    columns.filter((x) => isIn(x, 0)),
    columns.filter((x) => isIn(x, h - 1)),
    rows.filter((y) => isIn(0, y)),
    rows.filter((y) => isIn(w - 1, y)),
  ]
  if (atEdges.some((pixels) => pixels.length > GOOD_PART * length)) return "cut_off"
  return (length * width) / w < SHORTEST_PX ? "small" : null
}
