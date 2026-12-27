import { Matrix4 } from "three"

import type { Mesh, Place } from "./mesh"
import type { Window2D } from "./window"

/** Size of a picture or of the window's room for it, in pixels. */
export interface Size {
  width: number
  height: number
}

/** Where a photo was taken from, as the engine tells it. */
export interface PhotoCamera {
  /** Turns places on the figure into places in front of the camera: three columns, then the shift. */
  from_world: number[]
  /** Distance of the picture plane, in pixels of the photo. */
  focal_px: number
  /** Where the line of sight meets the photo, in pixels from its upper left corner. */
  center_px: [number, number]
}

/** From where a person looks at the figure. */
export interface Eye {
  /** Degrees around the figure: 0 from the viewer's side, 90 from the front, where the head is. */
  turn: number
  /** Degrees looking down from above. */
  tilt: number
  /** The place in the middle of the picture. */
  target: Place
  /** From the eye to there. */
  distance: number
}

/** The four views that have a name. */
export type Side = "side" | "front" | "back" | "top"

/**
 * From where one sees a side of a figure that was turned on its base by so many degrees. Without a turn, its head points to
 * the viewer's right.
 */
export function eyeTo(side: Side, turned: number): Pick<Eye, "turn" | "tilt"> {
  if (side === "top") return { turn: 0, tilt: 90 }
  if (side === "front") return { turn: turned + 90, tilt: 12 }
  if (side === "back") return { turn: turned + 270, tilt: 12 }
  // Of its two flanks, the one nearer to the viewer.
  return { turn: ((((turned + 90) % 180) + 180) % 180) - 90, tilt: 12 }
}

/** From the figure to the eye, as a direction of length 1. */
export function towards({ turn, tilt }: Pick<Eye, "turn" | "tilt">): Place {
  const [around, up] = [radians(turn), radians(tilt)]
  return [Math.sin(around) * Math.cos(up), -Math.cos(around) * Math.cos(up), Math.sin(up)]
}

/** The sides of a raw model that can be up, as the engine calls them. */
export type Up = "x" | "-x" | "y" | "-y" | "z" | "-z"

const radians = (degrees: number) => (degrees * Math.PI) / 180

/** A 70 mm lens on film 36 mm wide, as in the engine's own pictures: near parts don't look too large. */
const focal = (size: Size) => (Math.min(size.width, size.height) * 70) / 36

/** Turns places on the figure into places in front of the eye: x to the right, y up, looking along -z. */
export function eyeMatrix({ turn, tilt, target, distance }: Eye): Matrix4 {
  return new Matrix4()
    .makeTranslation(0, 0, -distance)
    .multiply(new Matrix4().makeRotationX(radians(tilt - 90)))
    .multiply(new Matrix4().makeRotationZ(radians(-turn)))
    .multiply(new Matrix4().makeTranslation(-target[0], -target[1], -target[2]))
}

/** From places in front of a camera to the picture, for what lies between `near` and `far`. */
export function lens(focal: number, center: [number, number], size: Size, near: number, far: number): Matrix4 {
  const { width: w, height: h } = size
  // prettier-ignore
  return new Matrix4().set(
    (2 * focal) / w, 0, 1 - (2 * center[0]) / w, 0,
    0, (2 * focal) / h, (2 * center[1]) / h - 1, 0,
    0, 0, -(far + near) / (far - near), (-2 * far * near) / (far - near),
    0, 0, -1, 0,
  )
}

export function eyeLens(size: Size, near: number, far: number, top = 0): Matrix4 {
  return lens(focal(size), [size.width / 2, (size.height + top) / 2], size, near, far)
}

/** How many pixels a mm at a distance from the eye takes. */
export const pixelsPerMm = (size: Size, distance: number) => focal(size) / distance

/** The camera of a photo turns places into the same frame as the eye does. */
export function photoMatrix({ from_world: m }: PhotoCamera): Matrix4 {
  // prettier-ignore
  return new Matrix4().set(m[0], m[3], m[6], m[9], m[1], m[4], m[7], m[10], m[2], m[5], m[8], m[11], 0, 0, 0, 1)
}

/** The lens of a photo that lies in the room somewhere. */
export function photoLens(camera: PhotoCamera, at: Window2D, size: Size, near: number, far: number): Matrix4 {
  const [x, y] = camera.center_px
  return lens(camera.focal_px * at.scale, [x * at.scale + at.x, y * at.scale + at.y], size, near, far)
}

/** How much room a mesh takes. */
export type Box = Pick<Mesh, "low" | "high">

/** Free mm between the figure and the height scale. */
export const SCALE_BESIDE = 9

/**
 * How far away the eye has to be to see a whole box from any turn. While it turns, the box stays inside an upright
 * cylinder; this is the distance from which the rims of that cylinder touch the borders of the picture. `beside` is what
 * else stands next to it, in its unit, and `keep` how many pixels stay free at each side instead of the usual ones.
 */
export function distanceToSee(
  { low, high }: Box,
  tilt: number,
  size: Size,
  beside: number,
  top = 0,
  keep?: number,
): number {
  const radius = Math.hypot(high[0] - low[0], high[1] - low[1]) / 2
  const height = (high[2] - low[2]) / 2
  const [sin, cos] = [Math.sin(radians(tilt)), Math.cos(radians(tilt))]
  // Half of the free room. Around a figure, the numbers of the scale need some of it too.
  const [besides, share] = beside > 0 ? [60, 0.41] : [16, 0.47]
  const width = (Math.max(size.width / 2 - (keep ?? besides), 20) * radius) / (radius + beside)
  const [x, y] = [width, (size.height - top) * share].map((half) => focal(size) / half)
  return Math.max(
    radius * Math.hypot(cos, x) + height * Math.abs(sin),
    radius * Math.abs(cos - y * sin) + height * Math.abs(sin + y * cos),
    radius * Math.abs(cos + y * sin) + height * Math.abs(sin - y * cos),
  )
}

/** Between two eyes, `share` of the way, turning the shorter way around. */
export function between(from: Eye, to: Eye, share: number): Eye {
  const mix = (a: number, b: number) => a + (b - a) * share
  const turn = ((((to.turn - from.turn) % 360) + 540) % 360) - 180
  return {
    turn: from.turn + turn * share,
    tilt: mix(from.tilt, to.tilt),
    target: [0, 1, 2].map((i) => mix(from.target[i], to.target[i])) as Place,
    distance: from.distance * (to.distance / from.distance) ** share,
  }
}

/** The side of a raw model that points up most on the screen. */
export function upOnScreen(eye: Eye): Up {
  // The second row of the turn: how much each axis points up.
  const m = eyeMatrix(eye).elements
  const up = [m[1], m[5], m[9]]
  const most = up.reduce((best, value, i) => (Math.abs(value) > Math.abs(up[best]) ? i : best), 0)
  return `${up[most] < 0 ? "-" : ""}${"xyz"[most]}` as Up
}
