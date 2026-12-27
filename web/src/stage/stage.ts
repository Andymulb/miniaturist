import {
  BufferAttribute,
  BufferGeometry,
  Camera,
  Color,
  DoubleSide,
  FrontSide,
  LinearMipmapLinearFilter,
  Mesh as Drawing,
  PlaneGeometry,
  Scene,
  Sphere,
  SRGBColorSpace,
  Vector3,
  Vector4,
  WebGLRenderer,
  WebGLRenderTarget,
} from "three"

import type { Area } from "./area"
import {
  between,
  distanceToSee,
  eyeLens,
  eyeMatrix,
  photoLens,
  photoMatrix,
  pixelsPerMm,
  SCALE_BESIDE,
  eyeTo,
  upOnScreen,
  type Box,
  type Eye,
  type PhotoCamera,
  type Side,
  type Size,
  type Up,
} from "./camera"
import { rise } from "./change"
import { Fingers } from "./fingers"
import { drawLines, drawOutline, drawScale } from "./ink"
import { labelSides, type LabelSide } from "./labels"
import type { Mesh, Place } from "./mesh"
import { enlarged, outlines, type Line } from "./outline"
import { letterWay, matrixOf, nameBox, plate, type Flat, type Preview } from "./preview"
import { Picker } from "./picker"
import {
  CLAY,
  MOST_FILAMENTS,
  figureMaterials,
  shadowMaterial,
  shapeMaterial,
  shared,
  sheetMaterial,
  type FigureMaterials,
} from "./shaders"
import { betweenWindows, closeUp, fitted, wheelZoom, zoomed, type Window2D } from "./window"

/** What a ring or a pin stays at. */
export interface Spot {
  at: Place
  /** Where it is in the photo, in pixels of it. If it is left out, `at` decides there too. */
  inPhoto?: [number, number]
  /** How deep inside of the figure the place can lie in mm and still count as seen. */
  within?: number
  /** The ring gets at least this large, in mm. */
  radius?: number
  /** Moves it away from another place, by so many pixels. */
  awayFrom?: { at: Place; pixels: number }
}

/** A line around something that a hand can move. */
export interface Outline {
  points: Place[]
  isBad: boolean
}

/** What a hand has taken hold of. All points are pixels of the picture. */
export interface Grab {
  move: (x: number, y: number) => void
  /** The hand lets go. */
  end: () => void
  /** Everything goes back to where it was. */
  cancel: () => void
}

/** What lies under a pointer and can be moved. */
export interface Grip {
  /** Name of the pointer over it. */
  cursor: string
  /** Only when the hand has moved a little. Before that, a press is a click. */
  take: () => Grab
}

/** A photo behind the figure. */
export interface PhotoView {
  /** Names the photo. The same one stays where it lies, for example with another cut-out. */
  id: string
  /** Address of the picture. It may be smaller than the photo. */
  url: string
  /** Size of the photo itself. All other numbers are pixels of it. */
  size: Size
  /** Null if nobody knows from where it was taken. Then no figure can lie over it. */
  camera: PhotoCamera | null
  /** The lines around the cut-out. */
  lines: Line[]
}

/** The colours of a figure. */
export interface Dye {
  /** One for each filament. None if each point has a colour of its own. */
  colours: string[]
  /**
   * The filament of each point, counted from 0. Null if all of them have the first one. Without filaments, it is red, green and
   * blue of each point.
   */
  points: Uint8Array<ArrayBuffer> | null
  /** The colour of the base, for one that is only being tried out. */
  base: string
}

/** Looks at nothing, for a photo without a camera. */
const NOWHERE: PhotoCamera = { from_world: [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, -1000], focal_px: 1000, center_px: [0, 0] }

/** A press that moves less than this many pixels is a click. */
const CLICK = 4
/** A finger is never as still as a mouse. */
const TAP = 8
const FLIGHT_MS = 400
/** The room before there is a figure, in mm. */
const EMPTY = { low: [-40, -25, 0] as Place, high: [40, 25, 70] as Place }
/** Free mat around the figure, in mm. */
const FREE = 10
/** Smallest radius of a ring in pixels. */
const RING = 12

/**
 * The figure on its measuring mat, turned by hand, or in front of a photo.
 *
 * Give it an element to live in, tell it what to `show`, and `dispose` of it in the end. It draws only after something
 * has changed. Whatever has words in it, such as rings with numbers, is ordinary HTML that `follow`s a place.
 */
export class Stage {
  /** A click on the picture, in pixels from its upper left corner. Ask `pick` or `hole` for the place. */
  onClick?: (x: number, y: number) => void
  /** Takes whatever a hand is moving out of it, and everything goes back to where it was. */
  letGo = () => {}
  /** Moves the view to a figure that has another size than the one before. Else all of it is shown. */
  onOtherSize?: () => void
  /** Finds what a hand can move at a point. Everything else turns the view. */
  gripAt?: (x: number, y: number) => Grip | null
  /** Hears from where somebody looks after turning the figure by hand. */
  onTurn?: (side: Pick<Eye, "turn" | "tilt">) => void
  /** Hears with each picture from where one looks at the figure. */
  onSide?: (side: Pick<Eye, "turn" | "tilt">) => void
  /** The pointer over everything that nobody can move. */
  cursor = "grab"

  private host: HTMLElement
  private renderer: WebGLRenderer
  private picker: Picker
  private scene = new Scene()
  private camera = new Camera()
  private materials: FigureMaterials = figureMaterials()
  private figure?: Drawing<BufferGeometry>
  private change: Drawing[] = []
  /** What is drawn instead of base and name while a change is being tried out. */
  private trial: { plate?: Drawing<BufferGeometry>; letters?: Drawing; reach: number } | null = null
  private line: Outline | null = null
  private shadow = new WebGLRenderTarget(256, 256, { generateMipmaps: true, minFilter: LinearMipmapLinearFilter })
  private isShadowOld = true
  private mat = new Drawing(new PlaneGeometry(2, 2), sheetMaterial(this.shadow.texture))
  private plane = new Drawing(new PlaneGeometry(2, 2), sheetMaterial(null))
  private image = new Image()
  private ink = document.createElement("canvas")
  /** Colour of the scale. */
  private quiet = ""
  private marks = { chosen: "", problem: "" }

  private room: Size = { width: 1, height: 1 }
  private mesh: Mesh | null = null
  private raw = false
  private eyes: { figure?: Eye; raw?: Eye } = {}
  /** From where somebody has looked before a glance. */
  private before?: Eye
  /** Whether somebody has already moved the view of the figure. */
  private isChosen = false
  /** The last figure and the last raw model, only their size. */
  private boxes: { figure?: Box; raw?: Box } = {}
  private photo?: PhotoView & { at?: Window2D; figure?: Line[] }
  private followers = new Map<HTMLElement, { spot: Spot; label: Size; side?: LabelSide }>()

  private frame = 0
  private flight = 0
  private settling = 0
  private stops = new AbortController()

  constructor(host: HTMLElement) {
    this.host = host
    const canvas = document.createElement("canvas")
    this.renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true, stencil: true })
    this.renderer.setClearColor(0, 0)
    this.picker = new Picker(this.renderer)
    this.image.alt = ""
    this.image.draggable = false
    for (const layer of [this.image, canvas, this.ink]) {
      layer.style.cssText = "position:absolute;left:0;top:0;max-width:none"
      if (layer !== canvas) layer.style.pointerEvents = "none"
    }
    this.image.hidden = true
    canvas.tabIndex = 0
    canvas.setAttribute("role", "img")
    this.ink.setAttribute("aria-hidden", "true")
    canvas.style.touchAction = "none"
    host.prepend(this.image, canvas, this.ink)

    this.camera.matrixWorldAutoUpdate = false
    for (const sheet of [this.mat, this.plane]) {
      sheet.frustumCulled = false
      this.scene.add(sheet)
    }
    this.mat.renderOrder = 10
    this.plane.renderOrder = 11
    this.plane.visible = false
    this.layMat()

    const { signal } = this.stops
    this.listen(canvas, signal)
    canvas.addEventListener("webglcontextrestored", () => this.redraw({ shadow: true }), { signal })
    window.addEventListener("resize", () => this.resize(), { signal })
    const dark = matchMedia("(prefers-color-scheme: dark)")
    dark.addEventListener("change", () => (this.readColors(), this.redraw()), { signal })
    const observer = new ResizeObserver(() => this.resize())
    observer.observe(host)
    signal.addEventListener("abort", () => observer.disconnect())
    this.readColors()
    this.resize()
    // The numbers on the scale need the typeface.
    void document.fonts.ready.then(() => this.redraw())
  }

  /** The canvas, for its name, its focus and the pointer over it. */
  get canvas(): HTMLCanvasElement {
    return this.renderer.domElement
  }

  /**
   * Shows a figure, or a raw model in its own colours. The view stays as it is, one for figures and one for raw models,
   * unless this one has another size altogether.
   */
  show(mesh: Mesh | null, raw = false) {
    this.figure?.geometry.dispose()
    this.figure?.removeFromParent()
    this.figure = undefined
    this.compare(null)
    this.preview(null)
    this.mesh = mesh
    this.raw = raw
    if (this.photo) this.photo.figure = undefined
    if (mesh) {
      const material = !raw ? "figure" : mesh.colors ? "raw" : "rawGrey"
      this.figure = drawing(geometryOf(mesh), this.materials[material], 3)
      this.scene.add(this.figure)
      if (!this.photo) this.keepInView(mesh)
    }
    this.layMat()
    this.redraw({ shadow: true })
  }

  /**
   * Draws what a change took off in red and what it added in blue, until the next `show` or `compare(null)`. A base stays
   * grey. `before` is the figure as it was. The upper sides of both bases are in mm, 0 without a base. Returns false, and
   * draws nothing, if the two have no body in common, as after a turn or with another height, or if nothing changed.
   */
  compare(before: Mesh | null, baseBefore = 0, baseAfter = baseBefore): boolean {
    this.change[0]?.geometry.dispose()
    for (const drawing of this.change) drawing.removeFromParent()
    this.change = []
    this.materials.figure.stencilWrite = false
    const by = before && this.mesh && this.figure ? rise(before, this.mesh, baseBefore, baseAfter) : undefined
    if (before && this.figure && by !== undefined) {
      const { before: ghost, probe, added, gone } = this.materials
      for (const material of [ghost, gone]) {
        material.uniforms.rise.value = by
        material.uniforms.baseTop.value = baseBefore
      }
      probe.uniforms.above.value = aboveBase(baseAfter)
      gone.uniforms.above.value = aboveBase(baseBefore)
      const [old, now] = [geometryOf(before), this.figure.geometry]
      this.change = [drawing(old, ghost, 1), drawing(now, probe, 2), drawing(now, added, 4), drawing(old, gone, 5)]
      this.change[1].onAfterRender = (renderer) => renderer.clearDepth()
      this.scene.add(...this.change)
      this.materials.figure.stencilWrite = true
    }
    this.redraw()
    return by !== undefined
  }

  /** Draws how the figure would stand, until the next `show` or `preview(null)`. Nothing is computed for that. */
  preview(preview: Preview | null) {
    const { figure, plate: ofPlate, letters } = this.materials
    this.trial?.plate?.geometry.dispose()
    this.trial?.plate?.removeFromParent()
    this.trial?.letters?.removeFromParent()
    this.trial = null
    const isShown = !!preview && !!this.figure && !this.raw
    const box = isShown && nameBox(preview.from)
    figure.uniforms.way.value.copy(matrixOf(isShown ? preview.way : null))
    figure.uniforms.above.value = isShown ? aboveBase(preview.from.base?.thickness_mm) : -1e9
    figure.uniforms.letterPart.value = box ? -1 : 0
    // Where the feet ended in the base, the figure is open.
    figure.side = isShown ? DoubleSide : FrontSide
    if (isShown) {
      const { from, to } = preview
      this.trial = { reach: Math.max(0, ...(to.base?.rim ?? []).map((point) => Math.hypot(...point))) }
      if (to.base) {
        this.trial.plate = drawing(plate(to.base), ofPlate, 3)
        this.scene.add(this.trial.plate)
      }
      const way = letterWay(from, to)
      if (box && way) {
        letters.uniforms.letterPart.value = 1
        letters.uniforms.way.value.copy(way)
        for (const material of [figure, letters]) material.uniforms.nameBox.value.copy(box)
        this.trial.letters = drawing(this.figure!.geometry, letters, 3)
        this.scene.add(this.trial.letters)
      }
    }
    this.redraw({ shadow: true })
  }

  /** Draws a line around something, or takes it away. */
  outline(line: Outline | null) {
    this.line = line
    this.redraw()
  }

  /** Shows a photo behind the figure, seen from where it was taken, or goes back to the mat. */
  behind(photo: PhotoView | null) {
    const before = this.photo
    if (before?.id !== photo?.id) this.stopFlight()
    this.photo = undefined
    this.image.hidden = !photo
    if (photo) {
      this.image.src = photo.url
      this.photo = { ...photo, at: before?.id === photo.id ? before.at : undefined }
    } else {
      this.image.removeAttribute("src")
      this.fade(1)
    }
    this.redraw()
  }

  /** How much of the figure covers the photo, from 0 to 1. */
  fade(share: number) {
    this.canvas.style.opacity = String(share)
  }

  /** Gives the figure its colours, until the next `show`. Without them it is grey. */
  dye(dye: Dye | null) {
    const { figure, letters, plate: ofPlate } = this.materials
    const colours = Array.from({ length: MOST_FILAMENTS }, (_, i) => new Color(dye?.colours[i] ?? CLAY))
    const isFull = dye?.colours.length === 0
    for (const { uniforms } of [figure, letters]) {
      uniforms.filaments.value = colours
      uniforms.isFull.value = isFull
    }
    ofPlate.uniforms.clay.value = dye ? new Color(dye.base) : CLAY
    if (this.figure) setPoints(this.figure.geometry, isFull ? "own" : "filament", dye?.points ?? null)
    this.redraw()
  }

  /** Shows a marking until the next `show` or `mark(null)`: 1 for each of its points. */
  mark(points: Dye["points"]) {
    if (this.figure) setPoints(this.figure.geometry, "marked", points)
    this.redraw()
  }

  /** Darkens raised letters whose upper side is at this height in mm. */
  letters(top: number | null) {
    shared.letters.value = top ?? -1e9
    this.redraw()
  }

  /** Tints the area of a repair, as strong as the repair will be at each place. */
  tint(area: Area | null) {
    shared.areaReach.value = area?.reach ?? 0
    shared.areaStrength.value = area?.strength ?? 1
    shared.areaIsEven.value = area?.isEven ?? false
    shared.areaAbove.value = aboveBase(area?.baseTop)
    if (area) shared.areaAt.value.set(...area.at)
    this.redraw()
  }

  /** Shows a flat cut at a height in mm: a plane, and everything below it pale. */
  cut(height: number | null) {
    // A hair higher, because it often lies in the top of the base, and then nobody could tell which of them is in front.
    const seen = height === null ? null : height + 0.05
    shared.cut.value = seen ?? -1e9
    this.plane.visible = seen !== null
    if (seen !== null) this.plane.position.z = seen
    this.plane.updateMatrixWorld()
    this.redraw()
  }

  /** Looks from a side at first, as long as nobody has chosen another one. */
  beginAt(turn: number) {
    if (this.isChosen || !this.mesh || this.raw || this.photo) return
    this.fly(this.whole(turn, this.eye.tilt))
  }

  /**
   * Turns to one of the views that have a name, for a figure that was turned on its base by so many degrees. Without a
   * name, shows the whole figure from where one looks now.
   */
  look(side?: Side, turned = 0) {
    const { turn, tilt } = side ? eyeTo(side, turned) : this.eye
    this.fly(this.whole(turn, tilt))
  }

  /** Flies to a part of the figure. `keep` is room in pixels for what stands around it. */
  lookFrom(turn: number, tilt: number, box: Box = this.box, keep?: number) {
    const beside = keep === undefined ? {} : { beside: 0, keep }
    this.fly({ ...this.whole(turn, tilt, box, beside) })
  }

  /** Looks at the head of a figure that was turned by so many degrees, until null brings the view back. */
  glance(turned: number | null) {
    if (turned === null) {
      if (this.before) this.fly(this.before)
      this.before = undefined
    } else if (!this.before) {
      this.before = this.eye
      this.look("front", turned)
    }
  }

  /** Looks from another side at once. Distance and middle stay. Without a figure, nothing happens. */
  turnTo({ turn, tilt }: Pick<Eye, "turn" | "tilt">) {
    if (!this.mesh) return
    this.stopFlight()
    this.eye = { ...this.eye, turn, tilt }
    this.redraw()
  }

  /** From where one looks, in degrees around the figure. */
  get turnOfEye(): number {
    return this.eye.turn
  }

  /** From where one looks. */
  get side(): Pick<Eye, "turn" | "tilt"> {
    return this.eye
  }

  /** Where a point of the picture lies at a height in mm. Null if one looks along that plane, or from below. */
  onLevel(x: number, y: number, height: number): Flat | null {
    const camera = this.aimed()
    const sight = new Vector3((2 * x) / this.room.width - 1, 1 - (2 * y) / this.room.height, 0.5)
      .applyMatrix4(camera.projectionMatrix.clone().invert())
      .applyMatrix4(camera.matrixWorld)
      .sub(this.position)
      .normalize()
    if (sight.z > -0.08) return null
    const { x: right, y: back, z: up } = this.position
    const far = (height - up) / sight.z
    return [right + far * sight.x, back + far * sight.y]
  }

  /** Where a spot appears, in pixels. */
  seenAt(spot: Spot): [number, number] {
    this.aimed()
    return this.spotted(spot)
  }

  /** Flies to a place, to a side from which nothing hides it. `around` is how much of the figure to show, in mm. */
  lookAt(place: Place, around?: number) {
    const { low, high } = this.box
    const reach = around ?? (high[2] - low[2]) / 5
    const distance = 7 * reach
    // Outwards from the middle, as if the figure were as wide as it is long. Else a flank would be seen from the front.
    const [x, y] = [0, 1].map((i) => (place[i] - (low[i] + high[i]) / 2) / Math.max(high[i] - low[i], 0.1))
    const outwards = (Math.atan2(x, -y) * 180) / Math.PI
    const eyes = [10, 40].flatMap((tilt) =>
      [0, 30, -30, 60, -60, 90, -90, 135, -135, 180].map((by) => ({
        turn: outwards + by,
        tilt,
        target: place,
        distance,
      })),
    )
    this.fly(eyes.find((eye) => this.isInSight(place, eye)) ?? eyes[0])
  }

  /** Flies to a place in the photo, in pixels of it. `around` is how much of the figure to show, in mm. */
  lookAtPhoto(place: [number, number], around: number) {
    const { photo } = this
    if (!photo) return
    this.flyOverPhoto(photo, closeUp(place, around * this.pixelsOfPhotoPerMm(photo), photo.size, this.room))
  }

  /** Shows all of the photo. */
  showAllOfPhoto() {
    if (this.photo) this.flyOverPhoto(this.photo, fitted(this.photo.size, this.room))
  }

  /** How a photo lies in the room, in pixels of it. Null if it isn't there. */
  windowOf(photo: string): Window2D | null {
    return this.photo?.id === photo ? this.photoAt(this.photo) : null
  }

  /** Lets the photo lie as it lay where somebody has worked on it. */
  layPhoto(photo: string, at: Window2D) {
    if (this.photo?.id !== photo) return
    this.stopFlight()
    this.photo.at = at
    this.redraw()
  }

  /** Comes nearer or goes away, for buttons and keys: 2 shows everything twice as large. */
  zoom(by: number) {
    this.zoomAt(this.room.width / 2, this.room.height / 2, by)
  }

  /** The place on the figure under a point of the picture, or null beside it. */
  pick(x: number, y: number): Place | null {
    return this.figure ? this.picker.square(this.figure.geometry, this.aimed(), this.room, x, y, 0.5, 1)(x, y) : null
  }

  /**
   * The middle of a hole under a point of the picture. A ray into a hole hits whatever lies behind it. So this looks
   * around the point in a ring that is wider than any hole which a repair with this reach can close, and takes the middle
   * of the depths that it finds there.
   */
  hole(x: number, y: number, reach: number): Place | null {
    if (!this.figure) return null
    const camera = this.aimed()
    const depth = (place: Place) => -new Vector3(...place).applyMatrix4(camera.matrixWorldInverse).z
    // The projection tells how many pixels a mm takes at a depth.
    const pixels = (0.6 * reach * camera.projectionMatrix.elements[5] * this.room.height) / 2
    const { low, high } = this.box
    const [near, far] = [new Vector3(...low), new Vector3(...high)]
    let middle = depth(near.clone().add(far).divideScalar(2).toArray()) - near.distanceTo(far) / 2
    middle = Math.max(middle, reach)
    const place = this.picker.square(this.figure.geometry, camera, this.room, x, y, pixels / middle + 1, 96)
    // How wide the ring has to be depends on how deep it lies. It starts too wide, as if the hole were at the very front.
    for (let round = 0; round < 4; round++) {
      const depths = Array.from({ length: 16 }, (_, i) => (i * Math.PI) / 8)
        .map((way) => place(x + (pixels / middle) * Math.cos(way), y + (pixels / middle) * Math.sin(way)))
        .flatMap((place) => (place ? [depth(place)] : []))
        .toSorted((a, b) => a - b)
      if (depths.length < 4) return null
      middle = depths[Math.floor(depths.length / 2)]
    }
    const sight = new Vector3((2 * x) / this.room.width - 1, 1 - (2 * y) / this.room.height, 0.5)
      .applyMatrix4(camera.projectionMatrix.clone().invert())
      .applyMatrix4(camera.matrixWorld)
      .sub(this.position)
    const ahead = new Vector3(0, 0, -1).transformDirection(camera.matrixWorld)
    sight.multiplyScalar(middle / sight.dot(ahead)).add(this.position)
    return [sight.x, sight.y, sight.z]
  }

  /** The middle of a hole at the point where one sees a place now. */
  holeNear(place: Place, reach: number): Place | null {
    this.aimed()
    return this.hole(...this.project(place), reach)
  }

  /** Which side of the raw model is up on the screen now. */
  up(): Up {
    return upOnScreen(this.eye)
  }

  /**
   * Keeps an element at a place on the figure. The element should have no size of its own and lie in the upper left corner
   * of the stage. It gets `--ring-radius` in pixels, `data-hidden` while the figure covers the place, and in `data-side` the
   * side on which its child with `data-label` covers nothing: right, left, above, below or none. Returns how to stop.
   */
  follow(element: HTMLElement, spot: Spot): () => void {
    const label = element.querySelector<HTMLElement>("[data-label]")
    // Until the next picture, a new one would stand in the corner.
    if (!element.style.transform) element.style.visibility = "hidden"
    this.followers.set(element, { spot, label: { width: label?.offsetWidth ?? 0, height: label?.offsetHeight ?? 0 } })
    this.redraw()
    return () => {
      this.followers.delete(element)
      this.redraw()
    }
  }

  /** Ends everything and gives all memory back. */
  dispose() {
    this.stops.abort()
    cancelAnimationFrame(this.frame)
    cancelAnimationFrame(this.flight)
    clearTimeout(this.settling)
    this.figure?.geometry.dispose()
    this.change[0]?.geometry.dispose()
    for (const sheet of [this.mat, this.plane]) {
      sheet.geometry.dispose()
      sheet.material.dispose()
    }
    for (const material of Object.values(this.materials)) material.dispose()
    this.shadow.dispose()
    this.picker.dispose()
    this.renderer.dispose()
    this.renderer.forceContextLoss()
    for (const layer of [this.image, this.canvas, this.ink]) layer.remove()
  }

  // Where one looks from.

  private get box() {
    return this.mesh ?? EMPTY
  }

  private get eye(): Eye {
    const kind = this.raw ? "raw" : "figure"
    const eye = this.eyes[kind] ?? this.whole(-24, 14)
    // The first figure decides what the first view shows, not the empty mat.
    if (this.mesh) this.eyes[kind] = eye
    return eye
  }

  private set eye(eye: Eye) {
    this.eyes[this.raw ? "raw" : "figure"] = eye
    if (!this.raw) this.isChosen = true
  }

  /** Shows all of a figure that has another size than the one before, as after another height or with another side up. */
  private keepInView({ low, high }: Mesh) {
    const kind = this.raw ? "raw" : "figure"
    const [before, eye] = [this.boxes[kind], this.eyes[kind]]
    this.boxes[kind] = { low, high }
    if (!before || !eye) return
    const [now, then] = [this.whole(0, 0), this.whole(0, 0, before)]
    const grown = now.distance / then.distance
    if (grown <= 1.1 && grown >= 0.6) return
    if (this.onOtherSize) this.onOtherSize()
    else this.eyes[kind] = this.whole(eye.turn, eye.tilt)
  }

  private get position(): Vector3 {
    return new Vector3().setFromMatrixPosition(this.camera.matrixWorld)
  }

  private whole(
    turn: number,
    tilt: number,
    box = this.box,
    { beside, keep }: { beside?: number; keep?: number } = {},
  ): Eye {
    const target = [0, 1, 2].map((i) => (box.low[i] + box.high[i]) / 2) as Place
    const distance = distanceToSee(box, tilt, this.room, beside ?? this.beside, this.top, keep)
    return { turn, tilt, target, distance }
  }

  /** A raw model has no scale beside it, and nobody knows its unit. */
  private get beside(): number {
    return this.raw ? 0 : SCALE_BESIDE
  }

  /** In a narrow window, the switch between the views takes this much of the picture at its upper edge, in pixels. */
  private get top(): number {
    return this.room.width < 480 && !this.raw ? 48 : 0
  }

  /** Points the camera at the figure as it is seen now. */
  private aimed(eye = this.eye): Camera {
    const { low, high } = this.box
    const middle = new Vector3(...low).add(new Vector3(...high)).divideScalar(2)
    // Everything that is drawn lies within this distance.
    const reach = this.raw
      ? middle.distanceTo(new Vector3(...high))
      : Math.max(Math.hypot(...this.matSize().map((side) => side + 5), high[2] / 2), 2 * (this.trial?.reach ?? 0))
    const { matrixWorldInverse, matrixWorld, projectionMatrix } = this.camera
    matrixWorldInverse.copy(this.photo ? photoMatrix(this.photo.camera ?? NOWHERE) : eyeMatrix(eye))
    matrixWorld.copy(matrixWorldInverse).invert()
    const away = -middle.applyMatrix4(matrixWorldInverse).z
    const far = away + reach
    const near = Math.max(away - reach, far / 1000)
    projectionMatrix.copy(
      this.photo
        ? photoLens(this.photo.camera ?? NOWHERE, this.photoAt(this.photo), this.room, near, far)
        : eyeLens(this.room, near, far, this.top),
    )
    return this.camera
  }

  /** Where the photo lies. At first, all of it can be seen. */
  private photoAt(photo: NonNullable<Stage["photo"]>): Window2D {
    photo.at ??= fitted(photo.size, this.room)
    return photo.at
  }

  /** How many pixels of the photo a mm in the middle of the figure takes. */
  private pixelsOfPhotoPerMm({ camera, size }: PhotoView): number {
    const { low, high } = this.box
    const middle = new Vector3(...low).add(new Vector3(...high)).divideScalar(2)
    if (!camera) return Math.max(size.width, size.height) / 100
    return camera.focal_px / -middle.applyMatrix4(photoMatrix(camera)).z
  }

  private fly(to: Eye) {
    if (this.photo) return
    const from = this.eye
    this.animate((share) => (this.eye = between(from, to, share)))
  }

  private flyOverPhoto(photo: NonNullable<Stage["photo"]>, to: Window2D) {
    const from = this.photoAt(photo)
    this.animate((share) => {
      // On the way, the same photo may come again with another cut-out.
      if (this.photo) this.photo.at = betweenWindows(from, to, share, this.room)
    })
  }

  /** Draws the way to somewhere else. `go` gets the share of it, from 0 to 1. */
  private animate(go: (share: number) => void) {
    this.stopFlight()
    const start = performance.now()
    const isStill = matchMedia("(prefers-reduced-motion: reduce)").matches
    const step = (now: number) => {
      const share = isStill ? 1 : Math.min(Math.max((now - start) / FLIGHT_MS, 0), 1)
      go(share * share * (3 - 2 * share))
      this.flight = share < 1 ? requestAnimationFrame(step) : 0
      this.redraw()
    }
    step(start)
  }

  private stopFlight() {
    cancelAnimationFrame(this.flight)
    this.flight = 0
  }

  /** Whether something of the figure stands between a place and an eye. */
  private isInSight(place: Place, eye: Eye): boolean {
    if (!this.figure) return true
    const camera = this.aimed(eye)
    const [x, y] = [this.room.width / 2, this.room.height / 2]
    return isInFront(place, this.picker.square(this.figure.geometry, camera, this.room, x, y, 1, 1)(x, y), camera)
  }

  // What a hand does.

  private listen(canvas: HTMLCanvasElement, signal: AbortSignal) {
    const { host } = this
    let start:
      | { x: number; y: number; onFigure: boolean; moves: boolean; dragged: boolean; grip: Grip | null; still: number }
      | undefined
    let grab: Grab | undefined
    /** Nothing moves any more until the hand presses again. */
    const giveUp = () => {
      grab?.cancel()
      grab = start = undefined
    }
    this.letGo = () => grab && giveUp()
    let last = { x: 0, y: 0 }
    const placeOf = (event: MouseEvent) => {
      const { left, top } = canvas.getBoundingClientRect()
      return { x: event.clientX - left, y: event.clientY - top }
    }
    // Rings lie over the canvas. One can pull and zoom there too.
    const isOver = ({ target }: Event) =>
      target === canvas || [...this.followers.keys()].some((element) => element.contains(target as Node))
    canvas.addEventListener("contextmenu", (event) => event.preventDefault(), { signal })
    const fingers = new Fingers()
    host.addEventListener(
      "pointerdown",
      (event) => {
        if (!isOver(event)) return
        this.stopFlight()
        if (event.pointerType === "touch" && fingers.set(event.pointerId, placeOf(event)) > 1) {
          giveUp()
          return
        }
        last = placeOf(event)
        const moves = event.button !== 0 || event.shiftKey || !!this.photo
        const grip = (!moves && this.gripAt?.(last.x, last.y)) || null
        const still = event.pointerType === "touch" ? TAP : CLICK
        start = { ...last, onFigure: event.target === canvas, moves, dragged: false, grip, still }
      },
      { signal },
    )
    host.addEventListener(
      "pointermove",
      (event) => {
        const pinch = fingers.move(event.pointerId, placeOf(event))
        if (pinch) {
          this.move(pinch.right, pinch.down)
          return this.zoomAt(pinch.x, pinch.y, pinch.by)
        }
        const { x, y } = placeOf(event)
        if (!start) {
          if (event.pointerType !== "touch") canvas.style.cursor = this.gripAt?.(x, y)?.cursor ?? this.cursor
          return
        }
        if (!start.dragged) {
          if (Math.hypot(x - start.x, y - start.y) < start.still) return
          start.dragged = true
          grab = start.grip?.take()
          // From here on it is no click on a ring any more, and it goes on outside of the stage.
          canvas.setPointerCapture(event.pointerId)
        }
        if (grab) grab.move(x, y)
        else if (start.moves) this.move(x - last.x, y - last.y)
        else this.turn((last.x - x) * 0.4, (y - last.y) * 0.4)
        last = { x, y }
      },
      { signal },
    )
    const end = (event: PointerEvent) => {
      fingers.delete(event.pointerId)
      const { x, y, onFigure, dragged } = start ?? {}
      if (event.type === "pointercancel") giveUp()
      grab?.end()
      grab = start = undefined
      if (event.type === "pointerup" && event.button === 0 && onFigure && !dragged) this.onClick?.(x!, y!)
    }
    // Let go outside of the stage, a press must not turn the figure later.
    window.addEventListener("pointerup", end, { signal })
    window.addEventListener("pointercancel", end, { signal })
    window.addEventListener("keydown", ({ key }) => void (key === "Escape" && this.letGo()), { signal })
    host.addEventListener(
      "wheel",
      (event) => {
        if (!isOver(event)) return
        event.preventDefault()
        this.stopFlight()
        const { x, y } = placeOf(event)
        this.zoomAt(x, y, wheelZoom(event))
      },
      { signal, passive: false },
    )
    const keys: Record<string, () => void> = {
      ArrowLeft: () => this.turn(10, 0),
      ArrowRight: () => this.turn(-10, 0),
      ArrowUp: () => this.turn(0, 10),
      ArrowDown: () => this.turn(0, -10),
      "+": () => this.zoom(1.2),
      "=": () => this.zoom(1.2),
      "-": () => this.zoom(1 / 1.2),
    }
    canvas.addEventListener(
      "keydown",
      (event) => {
        if (!(event.key in keys) || event.metaKey || event.ctrlKey || event.altKey) return
        event.preventDefault()
        this.stopFlight()
        keys[event.key]()
      },
      { signal },
    )
  }

  private turn(by: number, up: number) {
    // A photo has only one side. The arrow keys move it.
    if (this.photo) return this.move(5 * by, 5 * up)
    const { turn, tilt } = this.eye
    // A figure stands on its feet. A raw model may stand on its head, and then the other way around is the right one.
    const limited = this.raw ? tilt + up : Math.min(Math.max(tilt + up, -90), 90)
    const isUpsideDown = Math.cos((tilt * Math.PI) / 180) < -1e-6
    this.eye = { ...this.eye, turn: turn + (isUpsideDown ? -by : by), tilt: limited }
    this.onTurn?.(this.eye)
    this.redraw()
  }

  private move(right: number, down: number) {
    if (this.photo) {
      const at = this.photoAt(this.photo)
      this.photo.at = { ...at, x: at.x + right, y: at.y + down }
    } else {
      const { target, distance } = this.eye
      const [x, y] = [new Vector3(), new Vector3()]
      this.camera.matrixWorld.extractBasis(x, y, new Vector3())
      const mm = 1 / pixelsPerMm(this.room, distance)
      const to = new Vector3(...target).addScaledVector(x, -right * mm).addScaledVector(y, down * mm)
      this.eye = { ...this.eye, target: [to.x, to.y, to.z] }
    }
    this.redraw()
  }

  /** What is under the point stays there. */
  private zoomAt(x: number, y: number, by: number) {
    if (this.photo) {
      this.photo.at = zoomed(this.photoAt(this.photo), x, y, by, this.photo.size, this.room)
      return this.redraw()
    }
    const { low, high } = this.box
    const size = Math.hypot(...low.map((value, i) => high[i] - value))
    const distance = Math.min(Math.max(this.eye.distance / by, 0.1 * size), 10 * size)
    const share = 1 - distance / this.eye.distance
    this.move(-(x - this.room.width / 2) * share, -(y - this.room.height / 2) * share)
    this.eye = { ...this.eye, distance }
  }

  // Drawing.

  private resize() {
    const { clientWidth: width, clientHeight: height } = this.host
    if (!width || !height) return
    const density = Math.min(devicePixelRatio, 2)
    if (this.photo?.at) {
      this.photo.at.x += (width - this.room.width) / 2
      this.photo.at.y += (height - this.room.height) / 2
    }
    const isFirst = this.room.width === 1
    this.room = { width, height }
    if (isFirst) this.eyes = {}
    this.renderer.setPixelRatio(density)
    this.renderer.setSize(width, height)
    this.ink.width = Math.round(width * density)
    this.ink.height = Math.round(height * density)
    Object.assign(this.ink.style, { width: `${width}px`, height: `${height}px` })
    // An empty canvas would flash until the next picture.
    this.draw()
  }

  private readColors() {
    const style = getComputedStyle(this.host)
    const color = (name: string) => {
      const hex = style.getPropertyValue(name).trim()
      const [r, g, b, a = 1] = (hex.match(/[0-9a-f]{2}/gi) ?? []).map((part) => parseInt(part, 16) / 255)
      return { r, g, b, a }
    }
    const [floor, line, ground, chosen] = ["--mat-floor", "--mat-line", "--stage", "--mark-chosen"].map(color)
    const mat = this.mat.material.uniforms
    mat.floor_.value.setRGB(floor.r, floor.g, floor.b)
    mat.line.value.setRGB(line.r, line.g, line.b)
    mat.lineAlpha.value = line.a
    const plane = this.plane.material.uniforms
    plane.floor_.value.setRGB(chosen.r, chosen.g, chosen.b)
    plane.line.value.setRGB(chosen.r, chosen.g, chosen.b)
    plane.alpha.value = 0.22
    this.quiet = style.getPropertyValue("--muted-foreground")
    this.marks = {
      chosen: style.getPropertyValue("--mark-chosen"),
      problem: style.getPropertyValue("--mark-problem"),
    }
    shared.pale.value.setRGB(ground.r, ground.g, ground.b, SRGBColorSpace)
    shared.areaColor.value.setRGB(chosen.r, chosen.g, chosen.b, SRGBColorSpace)
  }

  /** Half the length and width of the squares on the mat, in whole squares, so that lines go through the middle. */
  private matSize(): [number, number] {
    const { low, high } = this.box
    const half = (i: number) => 10 * Math.ceil((Math.max(-low[i], high[i]) + FREE) / 10)
    return [half(0), half(1)]
  }

  private layMat() {
    const [x, y] = this.matSize()
    const { half_, squares } = this.mat.material.uniforms
    squares.value.set(x, y)
    half_.value.set(x + 5, y + 5)
    this.plane.material.uniforms.half_.value.set(x - FREE + 8, y - FREE + 8)
  }

  /** Asks for a new picture. Many wishes before the next one are one. */
  private redraw({ shadow = false } = {}) {
    this.isShadowOld ||= shadow
    this.frame ||= requestAnimationFrame(() => this.draw())
  }

  private draw() {
    cancelAnimationFrame(this.frame)
    this.frame = 0
    if (this.renderer.getContext().isContextLost()) return
    const { photo } = this
    this.mat.visible = !this.raw && !photo
    if (this.isShadowOld && this.mat.visible) this.drawShadow()
    const camera = this.aimed()
    this.renderer.render(this.scene, camera)

    const context = this.ink.getContext("2d")!
    const density = this.ink.width / this.room.width
    context.setTransform(density, 0, 0, density, 0, 0)
    context.clearRect(0, 0, this.room.width, this.room.height)
    if (photo) {
      const at = this.photoAt(photo)
      Object.assign(this.image.style, {
        left: `${at.x}px`,
        top: `${at.y}px`,
        width: `${photo.size.width * at.scale}px`,
        height: `${photo.size.height * at.scale}px`,
      })
      if (this.figure) photo.figure ??= this.outlineOfFigure(photo)
      drawLines(context, photo.lines, photo.figure ?? [], at)
    } else if (!this.raw && this.eye.tilt < 60 && this.eye.tilt > -30) {
      drawScale(context, this.box, this.eye.turn, (place) => this.project(place), this.quiet)
    }
    if (this.line && !photo) {
      const color = this.line.isBad ? this.marks.problem : this.marks.chosen
      drawOutline(
        context,
        this.line.points.map((place) => this.project(place)),
        color,
      )
    }
    this.placeFollowers()
    this.onSide?.(this.eye)
  }

  /** Where a place appears, in pixels. */
  private project(place: Place): [number, number] {
    const { matrixWorldInverse, projectionMatrix } = this.camera
    const p = new Vector4(...place, 1).applyMatrix4(matrixWorldInverse).applyMatrix4(projectionMatrix)
    return [((p.x / p.w + 1) / 2) * this.room.width, ((1 - p.y / p.w) / 2) * this.room.height]
  }

  private spotted({ at, awayFrom }: Spot): [number, number] {
    const [x, y] = this.project(at)
    if (!awayFrom) return [x, y]
    const from = this.project(awayFrom.at)
    const far = Math.max(Math.hypot(x - from[0], y - from[1]), 1e-3)
    const by = awayFrom.pixels / far
    return [x + (x - from[0]) * by, y + (y - from[1]) * by]
  }

  private placeFollowers() {
    if (this.followers.size === 0) return
    const { camera, photo } = this
    const rings = [...this.followers.values()].map(({ spot, label, side }) => {
      const at = photo && this.photoAt(photo)
      const [x, y] =
        at && spot.inPhoto ? [spot.inPhoto[0] * at.scale + at.x, spot.inPhoto[1] * at.scale + at.y] : this.spotted(spot)
      const depth = -new Vector3(...spot.at).applyMatrix4(camera.matrixWorldInverse).z
      const perMm = (camera.projectionMatrix.elements[5] * this.room.height) / 2 / depth
      return { x, y, radius: Math.max((spot.radius ?? 0) * perMm, RING), label, last: side }
    })
    const sides = labelSides(rings, this.room)
    ;[...this.followers].forEach(([element, follower], i) => {
      const { x, y, radius } = rings[i]
      element.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`
      element.style.visibility = ""
      element.style.setProperty("--ring-radius", `${radius.toFixed(1)}px`)
      element.dataset.side = follower.side = sides[i]
      if (photo) delete element.dataset.hidden
    })
    // What the figure covers is worth a question only when the picture has come to rest.
    clearTimeout(this.settling)
    if (!photo && !this.trial) this.settling = window.setTimeout(() => this.hideCovered(), 80)
  }

  private hideCovered() {
    if (!this.figure || this.photo || this.renderer.getContext().isContextLost()) return
    const camera = this.aimed()
    const place = this.picker.all(this.figure.geometry, camera, this.room)
    for (const [element, { spot }] of this.followers) {
      element.toggleAttribute("data-hidden", !isInFront(spot.at, place(...this.project(spot.at)), camera, spot.within))
    }
  }

  private drawShadow() {
    this.isShadowOld = false
    const { half_ } = this.mat.material.uniforms
    const { x, y } = half_.value
    // Lies under the mat and looks up, but as in a mirror, so that left stays left.
    const camera = new Camera()
    camera.matrixWorldAutoUpdate = false
    // prettier-ignore
    camera.matrixWorldInverse.set(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, -1, 0, 0, 0, 1)
    camera.projectionMatrix.makeOrthographic(-x, x, y, -y, 0, 1000)
    const scene = new Scene()
    // While a base is only being tried out, it alone tells how the shadow falls: the feet stand on it.
    const over = this.trial?.plate ?? this.figure
    if (over) scene.add(drawing(over.geometry, shadowMaterial(), 0))
    this.renderer.setRenderTarget(this.shadow)
    this.renderer.clear()
    this.renderer.render(scene, camera)
    this.renderer.setRenderTarget(null)
    scene.traverse((it) => it instanceof Drawing && (it.material as { dispose(): void }).dispose())
  }

  /** The figure as the photo's camera sees it, drawn once in the size of a usual screen and traced. */
  private outlineOfFigure({ camera, size }: PhotoView): Line[] {
    if (!camera) return []
    const scale = 1600 / Math.max(size.width, size.height)
    const [width, height] = [Math.round(size.width * scale), Math.round(size.height * scale)]
    const target = new WebGLRenderTarget(width, height, { samples: 4 })
    const [scene, material, eye] = [new Scene(), shapeMaterial(), new Camera()]
    scene.add(drawing(this.figure!.geometry, material, 0))
    eye.matrixWorldAutoUpdate = false
    eye.matrixWorldInverse.copy(photoMatrix(camera))
    eye.projectionMatrix.copy(photoLens(camera, { scale, x: 0, y: 0 }, { width, height }, 1, 1e4))
    this.renderer.setRenderTarget(target)
    this.renderer.clear()
    this.renderer.render(scene, eye)
    this.renderer.setRenderTarget(null)
    const pixels = new Uint8Array(4 * width * height)
    this.renderer.readRenderTargetPixels(target, 0, 0, width, height, pixels)
    target.dispose()
    material.dispose()
    // The graphics card counts rows from below.
    const values = Uint8Array.from({ length: width * height }, (_, i) => {
      const row = height - 1 - Math.floor(i / width)
      return pixels[4 * (row * width + (i % width))]
    })
    return enlarged(outlines({ width, height, values }), 1 / scale)
  }
}

/** A height that everything but the base lies above. */
const aboveBase = (baseTop = 0): number => (baseTop > 0 ? baseTop + 0.01 : -1e9)

/** True if a place lies on the visible side of the figure. A place in the middle of a leg counts as on it. */
function isInFront(place: Place, seen: Place | null, camera: Camera, within = 2.5): boolean {
  if (!seen) return true
  const depth = (place: Place) => -new Vector3(...place).applyMatrix4(camera.matrixWorldInverse).z
  return depth(place) - depth(seen) < within
}

function geometryOf({ positions, normals, colors, triangles, low, high }: Mesh): BufferGeometry {
  const geometry = new BufferGeometry()
  geometry.setAttribute("position", new BufferAttribute(positions, 3))
  geometry.setAttribute("normal", new BufferAttribute(normals, 4, true))
  if (colors) geometry.setAttribute("color", new BufferAttribute(colors, 4, true))
  geometry.setIndex(new BufferAttribute(triangles, 1))
  // three.js would go through all points for this.
  const middle = new Vector3(...low).add(new Vector3(...high)).divideScalar(2)
  geometry.boundingSphere = new Sphere(middle, middle.distanceTo(new Vector3(...high)))
  return geometry
}

/** Gives the graphics card a value for each point, such as its filament. Null gives all of them the first one, 0. */
function setPoints(geometry: BufferGeometry, name: "own" | "filament" | "marked", points: Dye["points"]) {
  const each = name === "own" ? 3 : 1
  const isWhole = points?.length === each * geometry.getAttribute("position").count
  const now = geometry.getAttribute(name) as BufferAttribute | undefined
  if (!now) {
    // Its own copy, because the next colours are written over it.
    if (points && isWhole) geometry.setAttribute(name, new BufferAttribute(points.slice(), each, each === 3))
    return
  }
  if (points && isWhole) now.set(points)
  else now.array.fill(0)
  now.needsUpdate = true
}

function drawing(geometry: BufferGeometry, material: Drawing["material"], order: number): Drawing<BufferGeometry> {
  const drawing = new Drawing(geometry, material)
  drawing.frustumCulled = false
  drawing.renderOrder = order
  return drawing
}
