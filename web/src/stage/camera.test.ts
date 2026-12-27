import { Vector4 } from "three"
import { expect, test } from "vitest"

import {
  between,
  distanceToSee,
  eyeLens,
  eyeMatrix,
  photoLens,
  photoMatrix,
  SCALE_BESIDE,
  eyeTo,
  upOnScreen,
  type Eye,
  type Side,
} from "./camera"
import type { Place } from "./mesh"

const ROOM = { width: 1072, height: 768 }

/** Where a place appears in the room, in pixels, by the way three.js goes. */
function seen(place: Place, matrices: ReturnType<typeof eyeMatrix>[], room = ROOM): [number, number] {
  const p = matrices.reduce((p, matrix) => p.applyMatrix4(matrix), new Vector4(...place, 1))
  return [((p.x / p.w + 1) / 2) * room.width, ((1 - p.y / p.w) / 2) * room.height]
}

/** Turned by 30 degrees around the viewer's x axis after looking along -y, 200 mm away. */
const PHOTO = {
  from_world: [1, 0, 0, 0, 0.5, Math.sqrt(0.75), 0, Math.sqrt(0.75), -0.5, 3, -40, -200].map(Math.fround),
  focal_px: 4000,
  center_px: [2100, 1400] as [number, number],
}

test("a photo's camera sees a place where the engine sees it", () => {
  const m = PHOTO.from_world
  for (const place of [
    [0, 0, 0],
    [30, -12, 55],
    [-41, 10, 3],
  ] as Place[]) {
    // `Camera::project` of the engine.
    const [x, y, z] = [0, 1, 2].map((i) => m[i] * place[0] + m[3 + i] * place[1] + m[6 + i] * place[2] + m[9 + i])
    const engine = [2100 + (x * 4000) / -z, 1400 - (y * 4000) / -z]
    const at = { scale: 0.2, x: 50, y: 30 }
    const [left, top] = seen(place, [photoMatrix(PHOTO), photoLens(PHOTO, at, ROOM, 10, 500)])
    expect((left - at.x) / at.scale).toBeCloseTo(engine[0], 6)
    expect((top - at.y) / at.scale).toBeCloseTo(engine[1], 6)
  }
})

const eye = (more: Partial<Eye>): Eye => ({ turn: 0, tilt: 0, target: [0, 0, 35], distance: 250, ...more })
const look = (place: Place, more: Partial<Eye>) => seen(place, [eyeMatrix(eye(more)), eyeLens(ROOM, 10, 500)])

test("the four views show the sides they are called after", () => {
  const [head, viewer, top]: Place[] = [
    [40, 0, 35],
    [0, -20, 35],
    [0, 0, 70],
  ]
  const [x, y] = [ROOM.width / 2, ROOM.height / 2]
  expect(look(head, eyeTo("side", 0))[0]).toBeGreaterThan(x + 50)
  expect(look(viewer, eyeTo("front", 0))[0]).toBeLessThan(x - 50)
  expect(look(viewer, eyeTo("back", 0))[0]).toBeGreaterThan(x + 50)
  expect(look(top, eyeTo("side", 0))[1]).toBeLessThan(y - 50)
  expect(look(viewer, eyeTo("top", 0))[1]).toBeGreaterThan(y + 50)
})

test("they stay the same sides when the figure is turned on its base", () => {
  /** How far the eye is turned away from the head. */
  const fromHead = (side: Side, turned: number) => (((eyeTo(side, turned).turn - turned) % 360) + 360) % 360
  for (const turned of [0, 90, 180, -90, 30]) {
    expect(fromHead("front", turned)).toBe(90)
    expect(fromHead("back", turned)).toBe(270)
    expect([0, 180]).toContain(fromHead("side", turned))
    // The side with the name stays in sight as far as possible.
    expect(Math.abs(eyeTo("side", turned).turn)).toBeLessThanOrEqual(90)
  }
})

test("a figure fits into the room from every turn", () => {
  const box = { low: [-45, -25, 0] as Place, high: [45, 25, 73] as Place }
  for (const tilt of [-60, 0, 12, 45, 90]) {
    const distance = distanceToSee(box, tilt, ROOM, SCALE_BESIDE)
    let farthest = 0
    for (let turn = 0; turn < 360; turn += 10) {
      for (let i = 0; i < 8; i++) {
        const corner: Place = [i & 1 ? 45 : -45, i & 2 ? 25 : -25, i & 4 ? 73 : 0]
        const [left, top] = look(corner, { turn, tilt, distance, target: [0, 0, 36.5] })
        farthest = Math.max(farthest, Math.abs(left / ROOM.width - 0.5), Math.abs(top / ROOM.height - 0.5))
      }
    }
    expect(farthest).toBeLessThan(0.42)
    expect(farthest).toBeGreaterThan(0.36)
  }
})

test("a raw model looks the same in every unit", () => {
  const far = (unit: number) => distanceToSee({ low: [0, 0, 0], high: [90 * unit, 50 * unit, 73 * unit] }, 14, ROOM, 0)
  expect(far(0.01)).toBeCloseTo(far(1) / 100)
})

test("a flight takes the shorter way around", () => {
  const [from, to] = [eye({ turn: 350, distance: 100 }), eye({ turn: 370 + 20, tilt: 30, distance: 400 })]
  expect(between(from, to, 0.5)).toEqual(eye({ turn: 370, tilt: 15, distance: 200 }))
  expect(between(eye({ turn: 10 }), eye({ turn: 270 }), 1).turn).toBe(-90)
})

test("tells which side of a raw model is up on the screen", () => {
  expect(upOnScreen(eye({ tilt: 20, turn: 77 }))).toBe("z")
  expect(upOnScreen(eye({ tilt: 170 }))).toBe("-z")
  expect(upOnScreen(eye({ tilt: 85 }))).toBe("y")
  expect(upOnScreen(eye({ tilt: 85, turn: 90 }))).toBe("-x")
  expect(upOnScreen(eye({ tilt: -80 }))).toBe("-y")
})
