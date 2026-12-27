import type { Size } from "./camera"

/** How a picture lies in the room: a pixel of it at `at` appears at `at * scale + (x, y)`. */
export interface Window2D {
  scale: number
  x: number
  y: number
}

/** Free pixels beside and above a picture that can be seen as a whole, for the buttons that lie over the room. */
const BESIDE = 32
const ABOVE = 64

/** All of a picture in the middle of the room. */
export function fitted(size: Size, room: Size): Window2D {
  const scale = Math.max(
    Math.min((room.width - 2 * BESIDE) / size.width, (room.height - 2 * ABOVE) / size.height),
    1 / Math.max(size.width, size.height),
  )
  return centered([size.width / 2, size.height / 2], scale, room)
}

/** Shows a place of the picture in the middle, and around it so many pixels of the picture. */
export function closeUp(place: [number, number], around: number, size: Size, room: Size): Window2D {
  const whole = fitted(size, room).scale
  const near = Math.min(room.width - 2 * BESIDE, room.height - 2 * ABOVE) / (2 * around)
  return centered(place, Math.min(Math.max(near, whole), 8 * whole), room)
}

/** Enlarges a picture. What is under the point stays there. */
export function zoomed(at: Window2D, x: number, y: number, by: number, size: Size, room: Size): Window2D {
  const fits = Math.min(room.width / size.width, room.height / size.height)
  const scale = Math.min(Math.max(at.scale * by, 0.5 * fits), 40 * fits)
  const kept = scale / at.scale
  return { scale, x: x - (x - at.x) * kept, y: y - (y - at.y) * kept }
}

/** Between two windows, `share` of the way. The place in the middle of the room moves evenly. */
export function betweenWindows(from: Window2D, to: Window2D, share: number, room: Size): Window2D {
  const middle = ({ scale, x, y }: Window2D) => [(room.width / 2 - x) / scale, (room.height / 2 - y) / scale]
  const [a, b] = [middle(from), middle(to)]
  const scale = from.scale * (to.scale / from.scale) ** share
  // Seen from far away, a step is smaller on the screen. So most of the way is covered while it is still small.
  const done = to.scale === from.scale ? share : (1 / from.scale - 1 / scale) / (1 / from.scale - 1 / to.scale)
  return centered([a[0] + (b[0] - a[0]) * done, a[1] + (b[1] - a[1]) * done], scale, room)
}

/** How much a turn of the wheel enlarges. */
export function wheelZoom(event: WheelEvent): number {
  // Lines instead of pixels from some mice. Two fingers that spread send small steps with "ctrlKey".
  const step = event.deltaY * (event.deltaMode ? 16 : 1) * (event.ctrlKey ? 0.01 : 0.002)
  return Math.exp(-Math.min(Math.max(step, -0.5), 0.5))
}

function centered([x, y]: [number, number], scale: number, room: Size): Window2D {
  return { scale, x: room.width / 2 - x * scale, y: room.height / 2 - y * scale }
}
