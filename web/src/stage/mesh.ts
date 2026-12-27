/** Three numbers: x to the viewer's right, y away from the viewer, z up. In mm, except on a raw model. */
export type Place = [number, number, number]

/** A figure or a raw model as it goes to the graphics card. */
export interface Mesh {
  /** x, y, z of each point. */
  positions: Float32Array<ArrayBuffer>
  /** x, y, z and a filler for each point, in parts of 32767. */
  normals: Int16Array<ArrayBuffer>
  /** Red, green, blue (sRGB) and a filler for each point. Only raw models have colours. */
  colors: Uint8Array<ArrayBuffer> | null
  /** Three numbers of points for each triangle. */
  triangles: Uint32Array<ArrayBuffer>
  /** Corners of the box around it. */
  low: Place
  high: Place
}

/**
 * Reads what the engine sends for a figure or a raw model: four u32 (points, triangles, 1 if there are colours, 0), then
 * points, normals, colours and triangles. Nothing is copied.
 */
export function readMesh(bytes: ArrayBuffer): Mesh {
  if (bytes.byteLength < 16) throw new Error("This isn't a mesh.")
  const [points, triangles, colored] = new Uint32Array(bytes, 0, 3)
  const colors = colored ? 4 * points : 0
  if (bytes.byteLength !== 16 + 20 * points + colors + 12 * triangles) throw new Error("The mesh isn't complete.")
  const positions = new Float32Array(bytes, 16, 3 * points)
  let at = 16 + 12 * points
  const normals = new Int16Array(bytes, at, 4 * points)
  at += 8 * points
  const mesh = {
    positions,
    normals,
    colors: colored ? new Uint8Array(bytes, at, colors) : null,
    triangles: new Uint32Array(bytes, at + colors, 3 * triangles),
  }
  return { ...mesh, ...box(positions) }
}

function box(positions: Float32Array): { low: Place; high: Place } {
  const low: Place = [Infinity, Infinity, Infinity]
  const high: Place = [-Infinity, -Infinity, -Infinity]
  for (let i = 0; i < positions.length; i++) {
    const value = positions[i]
    if (value < low[i % 3]) low[i % 3] = value
    if (value > high[i % 3]) high[i % 3] = value
  }
  return { low, high }
}

/** Further than this, in mm, a surface has gone away from a place. */
const MOVED = 1

/** Where a place on a figure lies after a change, or null if the surface isn't there any more. */
export function carried(place: Place, before: Mesh, after: Mesh): Place | null {
  const [old, now] = [nearest(before, place), nearest(after, place)]
  // Between the corners of large triangles, a place was far from all of them already.
  const moved = now.distance - old.distance
  if (moved > MOVED) return null
  return moved > 0.1 ? now.place : place
}

/** The point of a mesh nearest to a place, and how far away it is. */
function nearest(mesh: Mesh, place: Place): { place: Place; distance: number } {
  const p = mesh.positions
  let [best, at] = [Infinity, 0]
  for (let i = 0; i < p.length; i += 3) {
    const square = (p[i] - place[0]) ** 2 + (p[i + 1] - place[1]) ** 2 + (p[i + 2] - place[2]) ** 2
    if (square < best) [best, at] = [square, i]
  }
  return { place: [p[at], p[at + 1], p[at + 2]], distance: Math.sqrt(best) }
}
