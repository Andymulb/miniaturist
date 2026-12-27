import { SCALE_BESIDE } from "./camera"
import type { Mesh, Place } from "./mesh"
import type { Line } from "./outline"
import type { Window2D } from "./window"

/** The dark border of white lines, `--mark-ink` in look.css. */
export const INK = "#0f1a1f"

/** The outlines on a photo: white with a dark border for the photo's own, dashed where it is a guess, red for the figure. */
export function drawLines(context: CanvasRenderingContext2D, photo: Line[], figure: Line[], at: Window2D) {
  const stroke = (lines: Line[], sure: boolean, styles: [string, number][]) => {
    const path = new Path2D()
    for (const { points } of lines.filter((line) => line.sure === sure)) {
      path.moveTo(points[0] * at.scale + at.x, points[1] * at.scale + at.y)
      for (let i = 2; i < points.length; i += 2) {
        path.lineTo(points[i] * at.scale + at.x, points[i + 1] * at.scale + at.y)
      }
    }
    context.setLineDash(sure ? [] : [7, 6])
    for (const [color, width] of styles) {
      context.strokeStyle = color
      context.lineWidth = width
      context.stroke(path)
    }
    context.setLineDash([])
  }
  context.lineJoin = "round"
  stroke(figure, true, [
    ["#ffffffb0", 3.5],
    ["#c5301f", 1.75],
  ])
  for (const sure of [true, false])
    stroke(photo, sure, [
      [`${INK}c0`, 4],
      ["#ffffff", 2],
    ])
}

/** A line around something that a hand can move, white with its colour in the middle. */
export function drawOutline(context: CanvasRenderingContext2D, points: [number, number][], color: string) {
  const path = new Path2D()
  points.forEach(([x, y]) => path.lineTo(x, y))
  path.closePath()
  context.lineJoin = "round"
  for (const [style, width] of [
    ["#ffffffd9", 5],
    [color, 2.25],
  ] as const) {
    context.strokeStyle = style
    context.lineWidth = width
    context.stroke(path)
  }
}

/** A scale in mm to the left of the figure. It stands in the middle of its depth and turns along with the view. */
export function drawScale(
  context: CanvasRenderingContext2D,
  { low, high }: Pick<Mesh, "low" | "high">,
  turn: number,
  project: (place: Place) => [number, number],
  color: string,
) {
  const [right, away] = [Math.cos((turn * Math.PI) / 180), Math.sin((turn * Math.PI) / 180)]
  const [x, y] = [(low[0] + high[0]) / 2, (low[1] + high[1]) / 2]
  const beside = (Math.abs(right) * (high[0] - low[0]) + Math.abs(away) * (high[1] - low[1])) / 2 + SCALE_BESIDE
  const at = (height: number) => project([x - right * beside, y - away * beside, height])
  const top = 10 * Math.ceil(high[2] / 10)
  // Numbers need 24 pixels, small lines 4.
  const tall = Math.hypot(at(10)[0] - at(0)[0], at(10)[1] - at(0)[1])
  const every = [10, 20, 50, 100].find((step) => (step / 10) * tall > 24) ?? 100
  const small = [1, 5, 10].find((step) => (step / 10) * tall > 5) ?? 10
  context.strokeStyle = context.fillStyle = color
  context.lineWidth = 1
  context.font = "500 12px Rubik, sans-serif"
  context.textAlign = "right"
  context.textBaseline = "middle"
  context.beginPath()
  context.moveTo(...at(0))
  context.lineTo(...at(top))
  for (let height = 0; height <= top; height += small) {
    const [left, down] = at(height)
    const isNumber = height % every === 0
    context.moveTo(left, down)
    context.lineTo(left - (isNumber ? 10 : height % 5 === 0 ? 7 : 4), down)
    if (isNumber) context.fillText(height + every > top ? `${height} mm` : String(height), left - 14, down + 0.5)
  }
  context.stroke()
}
