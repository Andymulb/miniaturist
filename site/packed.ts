import type { Mesh, Place } from "../web/src/stage/mesh"

/**
 * A small file for a figure on the project page. It holds each triangle as a neighbour of one before it. So most points need
 * one byte for each direction: how far they are from where they would lie if both triangles made a flat parallelogram.
 */

/** Points lie on a grid of this many mm. */
const GRID = 0.005

/** What the page needs of a figure. `points` has `each` bytes for each point: its filament, or red, green and blue. */
export interface Figure {
  mesh: Mesh
  points: Uint8Array<ArrayBuffer> | null
}

/** Small numbers of both signs as small ones without a sign. */
const folded = (value: number) => (value < 0 ? -2 * value - 1 : 2 * value)
const unfolded = (value: number) => (value % 2 ? -(value + 1) / 2 : value / 2)

/** The sides of a triangle as its neighbours see them, each with the corner across. */
const SIDES = [
  [1, 0, 2],
  [2, 1, 0],
  [0, 2, 1],
]

/** Packs triangles with their points. The result is meant for gzip. */
export function pack(positions: Float32Array, triangles: Uint32Array, points: Uint8Array | null, each = 0): Uint8Array {
  const count = triangles.length / 3
  const numbers = new Map<number, number>()
  const from = new Map<string, number>()
  triangles.forEach((point, i) => from.set(`${point} ${triangles[i - (i % 3) + ((i + 1) % 3)]}`, i))
  const grid = (point: number) => [0, 1, 2].map((k) => Math.round(positions[3 * point + k] / GRID))
  const open: number[] = []
  const back: number[] = []
  const places: number[][] = [[], [], []]
  const colours: number[][] = Array.from({ length: each }, () => [])
  /** Writes a point: how many numbers ago it came, or 0 and all of it. */
  const give = (point: number, guess: number[], beside: number | null) => {
    const known = numbers.get(point)
    back.push(known === undefined ? 0 : numbers.size - known)
    if (known !== undefined) return
    numbers.set(point, numbers.size)
    grid(point).forEach((value, k) => places[k].push(folded(value - guess[k])))
    colours.forEach((list, k) => {
      list.push((points![each * point + k] - (beside === null ? 0 : points![each * beside + k])) & 255)
    })
  }
  const isDone = new Uint8Array(count)
  for (let start = 0; start < count; start++) {
    if (isDone[start]) continue
    isDone[start] = 1
    const [a, b, c] = triangles.subarray(3 * start, 3 * start + 3)
    give(a, [0, 0, 0], null)
    give(b, grid(a), a)
    give(c, grid(b), b)
    const waiting = [[a, b, c]]
    while (waiting.length > 0) {
      const triangle = waiting.pop()!
      let sides = 0
      SIDES.forEach(([p, q, r], side) => {
        const [one, two, across] = [triangle[p], triangle[q], triangle[r]]
        const at = from.get(`${one} ${two}`)
        if (at === undefined || isDone[Math.floor(at / 3)]) return
        isDone[Math.floor(at / 3)] = 1
        sides |= 1 << side
        const next = triangles[at - (at % 3) + ((at + 2) % 3)]
        const [x, y, z] = [grid(one), grid(two), grid(across)]
        give(next, x.map((value, k) => value + y[k] - z[k]), one)
        waiting.push([one, two, next])
      })
      open.push(sides)
    }
  }
  const bytes = (list: number[], by: number) => Uint8Array.from(list, (value) => Math.floor(value / 256 ** by) & 255)
  const parts = [
    new Uint8Array(Uint32Array.of(numbers.size, count, back.length, each).buffer),
    bytes(open, 0),
    ...[0, 1, 2].map((by) => bytes(back, by)),
    ...places.flatMap((list) => [bytes(list, 0), bytes(list, 1)]),
    ...colours.map((list) => bytes(list, 0)),
  ]
  const packed = new Uint8Array(parts.reduce((sum, { length }) => sum + length, 0))
  let at = 0
  for (const part of parts) {
    packed.set(part, at)
    at += part.length
  }
  return packed
}

/** Reads what `pack` has written. */
export function unpack(bytes: ArrayBuffer): Figure {
  const [size, count, length, each] = new Uint32Array(bytes, 0, 4)
  let at = 16
  const part = (length: number) => new Uint8Array(bytes, (at += length) - length, length)
  const open = part(count)
  const back = [part(length), part(length), part(length)]
  const places = [0, 1, 2].map(() => [part(size), part(size)])
  const colours = Array.from({ length: each }, () => part(size))

  const grid = new Int32Array(3 * size)
  const triangles = new Uint32Array(3 * count)
  const points = each > 0 ? new Uint8Array(each * size) : null
  let [known, read, filled, seen] = [0, 0, 0, 0]
  /** Reads a point that is expected at one + two - across, with the colour of `one`. -1 stands for none. */
  const take = (one: number, two: number, across: number): number => {
    const ago = back[0][read] + 256 * back[1][read] + 65536 * back[2][read]
    read++
    if (ago > 0) return known - ago
    const of = (point: number, k: number) => (point < 0 ? 0 : grid[3 * point + k])
    for (let k = 0; k < 3; k++) {
      const off = unfolded(places[k][0][known] + 256 * places[k][1][known])
      grid[3 * known + k] = of(one, k) + of(two, k) - of(across, k) + off
    }
    for (let k = 0; k < each; k++) points![each * known + k] = colours[k][known] + (one < 0 ? 0 : points![each * one + k])
    return known++
  }
  while (filled < triangles.length) {
    const a = take(-1, -1, -1)
    const b = take(a, -1, -1)
    triangles.set([a, b, take(b, -1, -1)], filled)
    const waiting = [filled]
    filled += 3
    while (waiting.length > 0) {
      const triangle = waiting.pop()!
      const sides = open[seen++]
      for (let side = 0; side < 3; side++) {
        if (!(sides & (1 << side))) continue
        const [one, two, across] = SIDES[side].map((corner) => triangles[triangle + corner])
        triangles.set([one, two, take(one, two, across)], filled)
        waiting.push(filled)
        filled += 3
      }
    }
  }
  const positions = Float32Array.from(grid, (value) => value * GRID)
  return { mesh: { positions, normals: normalsOf(positions, triangles), colors: null, triangles, ...boxOf(positions) }, points }
}

/** The mean of the triangles that meet at each point. Large ones count more, as in the engine (`shown_normals`). */
function normalsOf(p: Float32Array, triangles: Uint32Array): Int16Array<ArrayBuffer> {
  const sums = new Float32Array(p.length)
  for (let i = 0; i < triangles.length; i += 3) {
    const [a, b, c] = [3 * triangles[i], 3 * triangles[i + 1], 3 * triangles[i + 2]]
    const [ux, uy, uz] = [p[b] - p[a], p[b + 1] - p[a + 1], p[b + 2] - p[a + 2]]
    const [vx, vy, vz] = [p[c] - p[a], p[c + 1] - p[a + 1], p[c + 2] - p[a + 2]]
    const [x, y, z] = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx]
    const twice = Math.sqrt(x * x + y * y + z * z)
    for (const point of [a, b, c]) {
      sums[point] += x * twice
      sums[point + 1] += y * twice
      sums[point + 2] += z * twice
    }
  }
  const normals = new Int16Array((sums.length / 3) * 4)
  for (let i = 0; i < sums.length; i += 3) {
    const length = Math.hypot(sums[i], sums[i + 1], sums[i + 2]) || 1
    for (let k = 0; k < 3; k++) normals[(i / 3) * 4 + k] = Math.round((sums[i + k] / length) * 32767)
  }
  return normals
}

function boxOf(positions: Float32Array): { low: Place; high: Place } {
  const low: Place = [Infinity, Infinity, Infinity]
  const high: Place = [-Infinity, -Infinity, -Infinity]
  positions.forEach((value, i) => {
    low[i % 3] = Math.min(low[i % 3], value)
    high[i % 3] = Math.max(high[i % 3], value)
  })
  return { low, high }
}
