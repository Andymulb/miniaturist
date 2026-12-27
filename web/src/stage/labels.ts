import type { Size } from "./camera"

/** A ring on the picture with the size of its label, in pixels. Without a label it is 0. */
export interface Ring {
  x: number
  y: number
  radius: number
  label: Size
  /** Where the label was before. It stays there if it can, so that nothing jumps while the figure turns. */
  last?: LabelSide
}

/** On which side of its ring a label stands. "none" if there is no room for it. */
export type LabelSide = "right" | "left" | "above" | "below" | "none"

const SIDES: LabelSide[] = ["right", "left", "above", "below"]
/** Free pixels between a ring and its label. */
export const GAP = 6

type Box = [left: number, top: number, right: number, bottom: number]

/** Finds a side for each label where it covers no ring, no other label and no border. The first ones choose first. */
export function labelSides(rings: Ring[], room: Size): LabelSide[] {
  const circles = rings.map(({ x, y, radius }): Box => [x - radius, y - radius, x + radius, y + radius])
  const taken: Box[] = []
  const meets = (a: Box, b: Box) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
  return rings.map((ring, i) => {
    // A label of no size would keep others away from there.
    if (ring.label.width === 0) return "none"
    const isFree = (side: LabelSide) => {
      const box = labelBox(ring, side)
      const inside = box[0] >= 0 && box[1] >= 0 && box[2] <= room.width && box[3] <= room.height
      const covers =
        circles.some((circle, k) => k !== i && meets(box, circle)) || taken.some((other) => meets(box, other))
      if (inside && !covers) taken.push(box)
      return inside && !covers
    }
    const sides = ring.last && ring.last !== "none" ? [ring.last, ...SIDES] : SIDES
    return sides.find(isFree) ?? "none"
  })
}

function labelBox({ x, y, radius, label: { width: w, height: h } }: Ring, side: LabelSide): Box {
  const beside = radius + GAP
  switch (side) {
    case "right":
      return [x + beside, y - h / 2, x + beside + w, y + h / 2]
    case "left":
      return [x - beside - w, y - h / 2, x - beside, y + h / 2]
    case "above":
      return [x - w / 2, y - beside - h, x + w / 2, y - beside]
    default:
      return [x - w / 2, y + beside, x + w / 2, y + beside + h]
  }
}
