import { BufferAttribute, BufferGeometry, Matrix4 } from "three"

/** A point seen from above, in mm. */
export type Flat = [number, number]

/** What stands around a figure: its base and the name on it, as the engine tells them. */
export interface Around {
  /** The outline goes counter-clockwise and has no dents. */
  base: { rim: Flat[]; thickness_mm: number } | null
  /** Lower left, lower right, upper right and upper left corner for whoever reads it. */
  name: { corners: [Flat, Flat, Flat, Flat]; relief_mm: number } | null
}

/** How a figure would stand after a change, drawn from the one that is there. */
export interface Preview {
  /** As it is drawn now. */
  from: Around
  to: Around
  /** How the figure moves: three columns of a matrix, and then how far in mm. Null if it stays where it is. */
  way: number[] | null
}

export const matrixOf = (way: number[] | null) =>
  // prettier-ignore
  way ? new Matrix4().set(
    way[0], way[3], way[6], way[9],
    way[1], way[4], way[7], way[10],
    way[2], way[5], way[8], way[11],
    0, 0, 0, 1,
  ) : new Matrix4()

/** Radius of the upper edge of a base, as the engine makes it. */
const ROUNDING = 0.7

/** A base: its outline drawn up to its thickness, with a rounded upper edge. */
export function plate({ rim, thickness_mm }: NonNullable<Around["base"]>): BufferGeometry {
  const middle = [0, 1].map((axis) => rim.reduce((sum, point) => sum + point[axis], 0) / rim.length)
  const inset = ([x, y]: Flat, by: number): Flat => {
    const [right, back] = [x - middle[0], y - middle[1]]
    const share = 1 - by / Math.max(Math.hypot(right, back), by)
    return [middle[0] + right * share, middle[1] + back * share]
  }
  const arc = [0, 30, 60, 90].map((degrees) => (degrees * Math.PI) / 180)
  const levels = [
    { by: 0, z: 0 },
    ...arc.map((at) => ({
      by: ROUNDING * (1 - Math.cos(at)),
      z: thickness_mm - ROUNDING * (1 - Math.sin(at)),
    })),
  ]
  const positions = levels.flatMap(({ by, z }) => rim.flatMap((point) => [...inset(point, by), z]))
  positions.push(middle[0], middle[1], thickness_mm)
  const [around, top] = [rim.length, positions.length / 3 - 1]
  const triangles: number[] = []
  for (let i = 0; i < around; i++) {
    const next = (i + 1) % around
    for (let level = 0; level < levels.length - 1; level++) {
      const [a, b] = [level * around + i, level * around + next]
      triangles.push(a, b, b + around, a, b + around, a + around)
    }
    const last = (levels.length - 1) * around
    triangles.push(last + i, last + next, top)
  }
  const geometry = new BufferGeometry()
  geometry.setAttribute("position", new BufferAttribute(new Float32Array(positions), 3))
  geometry.setIndex(triangles)
  geometry.computeVertexNormals()
  return geometry
}

/** Turns shares of a name's length, height and relief into places in mm. */
function frameOf({ base, name }: Around): Matrix4 | null {
  if (!base || !name) return null
  const [at, right, , up] = name.corners
  // prettier-ignore
  return new Matrix4().set(
    right[0] - at[0], up[0] - at[0], 0, at[0],
    right[1] - at[1], up[1] - at[1], 0, at[1],
    0, 0, name.relief_mm, base.thickness_mm,
    0, 0, 0, 1,
  )
}

/** Turns places into shares: whatever lies between 0 and 1 in all three directions belongs to the name. */
export const nameBox = (around: Around): Matrix4 | null => frameOf(around)?.invert() ?? null

/** Brings the letters of a name from where they are to where they would be: moved, turned, larger, higher. */
export function letterWay(from: Around, to: Around): Matrix4 | null {
  const [now, back] = [frameOf(to), nameBox(from)]
  return now && back && now.multiply(back)
}
