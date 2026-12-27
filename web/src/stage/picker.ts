import {
  Camera,
  FloatType,
  Matrix4,
  Mesh,
  NearestFilter,
  Scene,
  WebGLRenderTarget,
  type BufferGeometry,
  type WebGLRenderer,
} from "three"

import type { Size } from "./camera"
import type { Place } from "./mesh"
import { placeMaterial } from "./shaders"

/**
 * Finds places on the figure under points of the picture. The graphics card draws the few pixels in question once more
 * and writes the place into each. That takes a few milliseconds, however many places are asked for.
 */
export class Picker {
  private renderer: WebGLRenderer
  private material = placeMaterial()
  private target = new WebGLRenderTarget(1, 1, { type: FloatType, minFilter: NearestFilter, magFilter: NearestFilter })
  private scene = new Scene()
  private camera = new Camera()

  constructor(renderer: WebGLRenderer) {
    this.renderer = renderer
  }

  /**
   * Draws the part of the picture around a point, up to `around` pixels away in both directions, as a grid of `count` x
   * `count` pixels. The answer tells the place at a point of the picture, or nothing where there is no figure.
   */
  square(figure: BufferGeometry, eye: Camera, room: Size, x: number, y: number, around: number, count: number) {
    const part = { left: x - around, top: y - around, width: 2 * around, height: 2 * around }
    return this.draw(figure, eye, room, part, { width: count, height: count })
  }

  /** The same for the whole picture, in a coarse grid. */
  all(figure: BufferGeometry, eye: Camera, room: Size) {
    const size = { width: Math.ceil(room.width / 3), height: Math.ceil(room.height / 3) }
    return this.draw(figure, eye, room, { left: 0, top: 0, ...room }, size)
  }

  private draw(
    figure: BufferGeometry,
    eye: Camera,
    room: Size,
    part: Size & { left: number; top: number },
    size: Size,
  ): (x: number, y: number) => Place | null {
    this.target.setSize(size.width, size.height)
    // Enlarges the part of the picture until it fills all of it.
    const [across, down] = [room.width / part.width, room.height / part.height]
    const middle = [part.left + part.width / 2, part.top + part.height / 2]
    const [right, up] = [1 - (2 * middle[0]) / room.width, (2 * middle[1]) / room.height - 1]
    // prettier-ignore
    const enlarge = new Matrix4().set(across, 0, 0, across * right, 0, down, 0, down * up, 0, 0, 1, 0, 0, 0, 0, 1)
    this.camera.matrixWorldAutoUpdate = false
    this.camera.matrixWorldInverse.copy(eye.matrixWorldInverse)
    this.camera.projectionMatrix.multiplyMatrices(enlarge, eye.projectionMatrix)

    const mesh = new Mesh(figure, this.material)
    mesh.frustumCulled = false
    this.scene.add(mesh)
    this.renderer.setRenderTarget(this.target)
    this.renderer.clear()
    this.renderer.render(this.scene, this.camera)
    this.renderer.setRenderTarget(null)
    this.scene.clear()
    const places = new Float32Array(4 * size.width * size.height)
    this.renderer.readRenderTargetPixels(this.target, 0, 0, size.width, size.height, places)

    return (x, y) => {
      const column = Math.floor(((x - part.left) / part.width) * size.width)
      const row = Math.floor((1 - (y - part.top) / part.height) * size.height)
      if (column < 0 || row < 0 || column >= size.width || row >= size.height) return null
      const at = 4 * (row * size.width + column)
      return places[at + 3] ? [places[at], places[at + 1], places[at + 2]] : null
    }
  }

  dispose() {
    this.material.dispose()
    this.target.dispose()
  }
}
