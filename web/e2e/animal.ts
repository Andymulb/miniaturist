import type { Browser } from "@playwright/test"

type Point = [number, number, number]
/** Two opposite corners. */
type Box = [Point, Point]

const LEG = 0.75
const BODY: Box[] = [
  [[-25, -10, 20], [25, 10, 40]],
  [[20, -5, 30], [38, 5, 52]],
  ...[[-20, -6], [20, -6], [-20, 6], [20, 6]].map(([x, y]): Box => [[x - LEG, y - LEG, 0], [x + LEG, y + LEG, 21]]),
] // prettier-ignore
const TAIL: Box = [[-38, -2, 34], [-24, 2, 38]] // prettier-ignore
/** Touches nothing. Its surface is 3 % of the body's. */
const LOOSE: Box = [[-4, -4, 52], [4, 4, 58]] // prettier-ignore
/** Too thin to print. */
const EAR: Box = [[24, -0.3, 51], [32, 0.3, 60]] // prettier-ignore

/** The four corners of each side of a box, counterclockwise from outside. */
function sidesOf([low, high]: Box): { corners: Point[]; normal: Point }[] {
  return [0, 1, 2].flatMap((axis) =>
    [-1, 1].map((sign) => {
      const [right, up] = [(axis + 1) % 3, (axis + 2) % 3]
      const around = [[0, 0], [1, 0], [1, 1], [0, 1]] // prettier-ignore
      const corners = (sign > 0 ? around : around.toReversed()).map(([a, b]) => {
        const corner: Point = [0, 0, 0]
        corner[axis] = (sign > 0 ? high : low)[axis]
        corner[right] = (a ? high : low)[right]
        corner[up] = (b ? high : low)[up]
        return corner
      })
      const normal: Point = [0, 0, 0]
      normal[axis] = sign
      return { corners, normal }
    }),
  )
}

/** The same body, but its front legs end 4 mm above the ground, as they often do in a 3D model from an AI. */
const SHORT = BODY.map(([[x, y, z], high]): Box => [[x, y, z === 0 && x > 0 ? 4 : z], high])

interface Shape {
  tail: boolean
  /** The front legs are too short. */
  isShort?: boolean
  hasEar?: boolean
}

/** A made-up animal on four thin legs, as an STL file. */
export function animal({ tail, isShort, hasEar }: Shape): Buffer {
  const triangles = [...(isShort ? SHORT : BODY), ...(tail ? [TAIL] : []), ...(hasEar ? [EAR] : [])]
    .flatMap(sidesOf)
    .flatMap(({ corners: [a, b, c, d], normal }) => [
      [normal, a, b, c],
      [normal, a, c, d],
    ])
  const file = Buffer.alloc(84 + 50 * triangles.length)
  file.writeUInt32LE(triangles.length, 80)
  triangles.forEach((points, i) => points.flat().forEach((value, j) => file.writeFloatLE(value, 84 + 50 * i + 4 * j)))
  return file
}

/** The same as a 3D model from an AI: a PLY file. It has no colours, or a brown body and a light head. */
export function animalFromAi({ tail, isLoose, isColoured }: AiShape): string {
  const sides = [...BODY, ...(tail ? [TAIL] : []), ...(isLoose ? [LOOSE] : [])].flatMap(sidesOf)
  const points = [...new Set(sides.flatMap(({ corners }) => corners.map((corner) => corner.join(" "))))]
  const faces = sides.map(({ corners }) => [4, ...corners.map((corner) => points.indexOf(corner.join(" ")))].join(" "))
  const numbers = ["x", "y", "z"].map((axis) => `property float ${axis}`)
  if (isColoured) numbers.push(...["red", "green", "blue"].map((name) => `property uchar ${name}`))
  const colours = points.map((point) => (Number(point.split(" ")[2]) > 45 ? " 225 205 170" : " 120 60 25"))
  const header = ["ply", "format ascii 1.0", `element vertex ${points.length}`, ...numbers]
  header.push(`element face ${faces.length}`, "property list uchar int vertex_indices", "end_header")
  return [...header, ...points.map((point, i) => (isColoured ? point + colours[i] : point)), ...faces, ""].join("\n")
}

interface AiShape {
  tail: boolean
  isLoose?: boolean
  isColoured?: boolean
}

/** The same animal with its tail in a photo: a PNG that is transparent all around, so that nobody has to cut it out. */
export async function photo(browser: Browser): Promise<Buffer> {
  const [turn, tilt, away] = [(-20 * Math.PI) / 180, (8 * Math.PI) / 180, 260]
  const seen = ([x, y, z]: Point): Point => {
    const [right, back] = [x * Math.cos(turn) + y * Math.sin(turn), y * Math.cos(turn) - x * Math.sin(turn)]
    const up = z - 26
    return [right, up * Math.cos(tilt) + back * Math.sin(tilt), back * Math.cos(tilt) - up * Math.sin(tilt) + away]
  }
  const sides = [...BODY, TAIL].flatMap(sidesOf).map(({ corners, normal }) => {
    const at = corners.map(seen)
    const points = at.map(([x, y, depth]) => [600 + (2800 * x) / depth, 450 - (2800 * y) / depth])
    const [[ax, ay], [bx, by], [cx, cy]] = points
    const light = 45 + 12 * normal[2] - 10 * normal[1] + 6 * normal[0]
    return {
      points,
      light,
      depth: Math.max(...at.map((it) => it[2])),
      isSeen: (bx - ax) * (cy - ay) < (by - ay) * (cx - ax),
    }
  })
  const drawn = sides.filter(({ isSeen }) => isSeen).toSorted((a, b) => b.depth - a.depth)
  const page = await browser.newPage({ viewport: { width: 1200, height: 900 } })
  const polygons = drawn.map(
    ({ points, light }) => `<polygon points="${points.join(" ")}" fill="hsl(30 35% ${light}%)"/>`,
  )
  await page.setContent(`<body style="margin:0"><svg width="1200" height="900">${polygons.join("")}</svg>`)
  const picture = await page.screenshot({ omitBackground: true })
  await page.close()
  return picture
}
