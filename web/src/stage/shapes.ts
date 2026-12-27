import type { Mesh, Place } from "./mesh"

/** A mesh as the engine sends it, for tests. */
export function bytesOf(points: Place[], triangles: Place[], colors?: Place[]): ArrayBuffer {
  const bytes = new ArrayBuffer(16 + points.length * (colors ? 24 : 20) + triangles.length * 12)
  const [numbers, view] = [new Uint32Array(bytes, 0, 4), new DataView(bytes)]
  numbers.set([points.length, triangles.length, colors ? 1 : 0, 0])
  let at = 16
  for (const value of points.flat()) (view.setFloat32(at, value, true), (at += 4))
  for (const [x, y, z] of points) {
    const length = Math.hypot(x, y, z) || 1
    for (const value of [x, y, z, 0]) (view.setInt16(at, (value / length) * 32767, true), (at += 2))
  }
  for (const color of colors ?? []) for (const value of [...color, 255]) view.setUint8(at++, value)
  for (const value of triangles.flat()) (view.setUint32(at, value, true), (at += 4))
  return bytes
}

/** A mesh of loose points, for functions that only look at those. */
export function pointsOnly(points: Place[]): Mesh {
  const none = { normals: new Int16Array(), colors: null, triangles: new Uint32Array() }
  return { positions: Float32Array.from(points.flat()), ...none, low: [0, 0, 0], high: [0, 0, 0] }
}
