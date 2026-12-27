/** A line around a shape, in pixels of the picture it comes from. */
export interface Line {
  /** x and y of each point, one after the other. */
  points: Float32Array
  /** False where the picture isn't sure where the shape ends. */
  sure: boolean
}

/** A grey picture: 255 on the shape, 0 beside it. */
export interface Grey {
  width: number
  height: number
  values: Uint8Array | Uint8ClampedArray
}

/**
 * By which edges of a cell a line enters and leaves it, for each set of corners that are inside. Corners are counted
 * clockwise from the upper left one, edges from the upper one. The shape always lies on the same side of the line.
 */
const WAYS: Record<number, [number, number][]> = {
  1: [[3, 0]],
  2: [[0, 1]],
  3: [[3, 1]],
  4: [[1, 2]],
  5: [
    [3, 0],
    [1, 2],
  ],
  6: [[0, 2]],
  7: [[3, 2]],
  8: [[2, 3]],
  9: [[2, 0]],
  10: [
    [0, 1],
    [2, 3],
  ],
  11: [[2, 1]],
  12: [[1, 3]],
  13: [[1, 0]],
  14: [[0, 3]],
}

/** The lines around a cut-out of any size, in pixels of its photo, which is `width` pixels wide. */
export const cutOutLines = (cutOut: Grey, width: number) =>
  enlarged(outlines(cutOut, Math.max(cutOut.width, cutOut.height) / 250), width / cutOut.width)

export const enlarged = (lines: Line[], by: number): Line[] =>
  lines.map(({ points, sure }) => ({ points: points.map((value) => value * by), sure }))

/**
 * Draws lines around everything in a picture that is more than half covered. With `doubt`, they are divided into parts
 * that are sure and parts that aren't: where the shape fades out over more than that many pixels on both sides.
 */
export function outlines(grey: Grey, doubt?: number): Line[] {
  const { width: w, height: h, values } = grey
  const at = (x: number, y: number) => (x < 0 || y < 0 || x >= w || y >= h ? 0 : values[y * w + x])
  const HALF = 127.5
  // Each place where a line crosses between two neighbouring pixels has a number. With a rim of one empty pixel around
  // the picture, all lines are closed.
  const [across, columns] = [(x: number, y: number) => 2 * ((y + 1) * columns + x + 1), w + 2]
  const next = new Map<number, number>()
  for (let y = -1; y < h; y++) {
    // The right corners of a cell are the left ones of the next. The brush draws this anew after every stroke.
    let left = 0
    for (let x = -1; x < w; x++) {
      const right = (at(x + 1, y) > HALF ? 2 : 0) + (at(x + 1, y + 1) > HALF ? 4 : 0)
      const set = left + right
      left = (right & 2 ? 1 : 0) + (right & 4 ? 8 : 0)
      if (set === 0 || set === 15) continue
      const edges = [across(x, y), across(x + 1, y) + 1, across(x, y + 1), across(x, y) + 1]
      for (const [from, to] of WAYS[set]) next.set(edges[from], edges[to])
    }
  }
  /** Where a line crosses: pixels have their middle at half numbers. */
  const crossing = (number: number): [number, number] => {
    const down = number % 2
    const pixel = (number - down) / 2
    const [x, y] = [(pixel % columns) - 1, Math.floor(pixel / columns) - 1]
    const [a, b] = [at(x, y), at(x + 1 - down, y + down)]
    const share = (HALF - a) / (b - a)
    return down ? [x + 0.5, y + 0.5 + share] : [x + 0.5 + share, y + 0.5]
  }
  const lines: Line[] = []
  for (const start of next.keys()) {
    const loop: [number, number][] = []
    for (let edge: number | undefined = start; edge !== undefined;) {
      loop.push(crossing(edge))
      const following: number | undefined = next.get(edge)
      next.delete(edge)
      edge = following
    }
    if (loop.length < 8) continue
    const whole = { points: Float32Array.from([...loop, loop[0]].flat()), sure: true }
    lines.push(...(doubt ? divided(loop, grey, doubt) : [whole]))
  }
  return lines
}

/** Divides a closed line where it gets sure or unsure. */
function divided(loop: [number, number][], grey: Grey, doubt: number): Line[] {
  const { width: w, height: h, values } = grey
  const share = (x: number, y: number) => {
    const [column, row] = [Math.floor(x), Math.floor(y)]
    return column < 0 || row < 0 || column >= w || row >= h ? 0 : values[row * w + column] / 255
  }
  const count = loop.length
  const point = (i: number) => loop[(i + count) % count]
  const unsure = loop.map(([x, y], i) => {
    const [[ax, ay], [bx, by]] = [point(i - 2), point(i + 2)]
    const length = Math.hypot(bx - ax, by - ay) || 1
    const [right, down] = [(-(by - ay) / length) * doubt, ((bx - ax) / length) * doubt]
    // The engine's cut-out is the mean of up to four looks at the photo, and one of them is worth a quarter.
    const [a, b] = [share(x + right, y + down), share(x - right, y - down)]
    return Math.max(a, b) < 0.8 || Math.min(a, b) > 0.2
  })
  // Single points mean nothing: the majority around a point counts.
  const around = Math.min(Math.ceil(2 * doubt), Math.floor(count / 4))
  let sum = 0
  for (let i = -around; i <= around; i++) sum += Number(unsure[(i + count) % count])
  const sure = loop.map((_, i) => {
    const is = sum <= around
    sum += Number(unsure[(i + around + 1) % count]) - Number(unsure[(i - around + count) % count])
    return is
  })
  const starts = loop.map((_, i) => i).filter((i) => sure[i] !== sure[(i - 1 + count) % count])
  if (starts.length === 0) return [{ points: Float32Array.from([...loop, loop[0]].flat()), sure: sure[0] }]
  return starts.map((start, i) => {
    const end = i + 1 < starts.length ? starts[i + 1] : starts[0] + count
    const points = Array.from({ length: end - start + 1 }, (_, k) => point(start + k))
    return { points: Float32Array.from(points.flat()), sure: sure[start] }
  })
}
