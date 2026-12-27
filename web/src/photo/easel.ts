import type { CutOut } from "@/engine"
import {
  cutOutLines,
  drawLines,
  fitted,
  INK,
  readGrey,
  wheelZoom,
  zoomed,
  type Grey,
  type Line,
  type Size,
  type Window2D,
} from "@/stage"
import { Fingers } from "@/stage/fingers"
import { hasMostOf, inForce, isChanged, subjectsOnly, type Edit } from "./edits"

/** What the easel needs: the photo, what belongs to the figure now, and the subjects that were found, by number. */
export interface EaselPictures {
  photo: Blob
  cutOut: Blob
  subjects: Map<number, Blob>
}

export interface EaselState {
  canUndo: boolean
  canStartAgain: boolean
  /** There is something to save. */
  isChanged: boolean
  /** Nothing belongs to the figure. */
  isEmpty: boolean
  /** Somewhere the outline is a guess. */
  isUnsure: boolean
  /** The subjects that belong to the figure. */
  subjects: number[]
}

/** How strongly everything that doesn't belong to the figure fades. */
const PALE = "rgb(255 255 255 / 0.68)"
/** One press of an arrow key moves the brush by this share of its size. */
const STEP = 0.25

interface Shape {
  grey: Grey
  /** White, and as opaque as a pixel belongs to it. */
  picture: OffscreenCanvas
}

/**
 * The photo on which somebody paints what belongs to the figure: that keeps its colours, everything else is pale. All
 * places and sizes in here are pixels of the cut-out, which is never larger than 2048 pixels, however large the photo is.
 */
export class Easel {
  readonly canvas = document.createElement("canvas")
  /** Diameter on the screen, in pixels. So the brush gets finer when one comes nearer. */
  size = 40
  adds = true
  onChange?: (state: EaselState) => void

  private readonly start: CutOut
  private readonly photo: ImageBitmap
  private readonly first: Shape
  private readonly subjects: Map<number, Shape>
  private readonly mask: OffscreenCanvas
  private readonly veil = new OffscreenCanvas(1, 1)
  private edits: Edit[] = []
  /** The cut-out after the last edit, and the lines around it. */
  private now: Grey
  private lines: Line[] = []

  private at?: Window2D
  private room: Size = { width: 0, height: 0 }
  /** Where the brush is, in the room. */
  private brush: { x: number; y: number } | null = null
  private stroke: Extract<Edit, { edit: "stroke" }> | null = null
  /** Option turns the brush around as long as it is pressed. */
  private isSwapped = false
  /** Space is pressed: the photo moves instead. */
  private isMoving = false
  private frame = 0
  private readonly stops = new AbortController()

  private constructor(start: CutOut, photo: ImageBitmap, first: Shape, subjects: Map<number, Shape>) {
    this.start = start
    this.photo = photo
    this.first = first
    this.now = first.grey
    this.subjects = subjects
    this.mask = new OffscreenCanvas(first.grey.width, first.grey.height)
    this.canvas.tabIndex = 0
    this.canvas.style.cssText = "display:block;touch-action:none;cursor:none"
    this.repaint()
  }

  static async open(start: CutOut, { photo, cutOut, subjects }: EaselPictures): Promise<Easel> {
    const all = [...subjects].map(async ([number, blob]) => [number, await shapeOf(blob)] as const)
    const [picture, first, shapes] = await Promise.all([createImageBitmap(photo), shapeOf(cutOut), Promise.all(all)])
    return new Easel(start, picture, first, new Map(shapes))
  }

  /** Puts the canvas into the room. */
  show(host: HTMLElement) {
    host.append(this.canvas)
    const { signal } = this.stops
    this.listen(signal)
    const observer = new ResizeObserver(() => this.resize(host))
    observer.observe(host)
    signal.addEventListener("abort", () => observer.disconnect())
    this.resize(host)
  }

  dispose() {
    this.stops.abort()
    cancelAnimationFrame(this.frame)
    this.canvas.remove()
    this.photo.close()
  }

  get state(): EaselState {
    const { start, edits, lines, subjects, now } = this
    return {
      canUndo: edits.length > 0,
      canStartAgain: inForce(edits).length > 0,
      isChanged: isChanged(start, edits),
      isEmpty: lines.length === 0,
      isUnsure: lines.some(({ sure }) => !sure),
      subjects: [...subjects].filter(([, shape]) => hasMostOf(now, shape.grey)).map(([number]) => number),
    }
  }

  /** How the photo lies in the room, for the stage, which counts in pixels of the photo itself. That is `width` wide. */
  windowFor(width: number): Window2D {
    const { scale, x, y } = this.window
    return { scale: (scale * this.mask.width) / width, x, y }
  }

  lie({ scale, x, y }: Window2D, width: number) {
    this.at = { scale: (scale * width) / this.mask.width, x, y }
    this.redraw()
  }

  /** Paints on, for example with a subject as a whole. */
  add(edit: Edit) {
    this.edits = [...this.edits, edit]
    if (edit.edit === "start_again") this.repaint()
    else this.paint(edit)
    this.finish()
  }

  undo() {
    if (this.stroke || this.edits.length === 0) return
    this.edits = this.edits.slice(0, -1)
    this.repaint()
    this.finish()
  }

  zoom(by: number) {
    this.zoomAt(this.room.width / 2, this.room.height / 2, by)
  }

  showAll() {
    this.at = undefined
    this.redraw()
  }

  /** What the engine gets: the numbers of subjects if there is nothing else, or a picture in white on black. */
  async result(): Promise<{ subjects: number[] } | { picture: File }> {
    const subjects = subjectsOnly(this.start, this.edits)
    if (subjects) return { subjects }
    const { width, height } = this.mask
    const flat = new OffscreenCanvas(width, height)
    const context = flat.getContext("2d")!
    context.fillRect(0, 0, width, height)
    context.drawImage(this.mask, 0, 0)
    const picture = await flat.convertToBlob({ type: "image/png" })
    return { picture: new File([picture], "cut-out.png", { type: picture.type }) }
  }

  private get window(): Window2D {
    return (this.at ??= fitted(this.mask, this.room))
  }

  /** Everything from the beginning. */
  private repaint() {
    const context = this.mask.getContext("2d")!
    context.globalCompositeOperation = "copy"
    context.drawImage(this.first.picture, 0, 0)
    for (const edit of inForce(this.edits)) this.paint(edit)
    this.trace()
  }

  /** One edit, or what is new in a stroke since the point `from`. */
  private paint(edit: Edit, from = 0) {
    if (edit.edit === "start_again") return
    const context = this.mask.getContext("2d")!
    context.globalCompositeOperation = edit.adds ? "source-over" : "destination-out"
    if (edit.edit === "subject") {
      const shape = this.subjects.get(edit.number)
      if (shape) context.drawImage(shape.picture, 0, 0)
      return
    }
    const { points, width } = edit
    const [x, y] = points[Math.max(from - 1, 0)]
    context.fillStyle = context.strokeStyle = "#fff"
    context.lineWidth = width
    context.lineCap = context.lineJoin = "round"
    context.beginPath()
    context.arc(x, y, width / 2, 0, 2 * Math.PI)
    context.fill()
    context.beginPath()
    context.moveTo(x, y)
    for (const point of points.slice(from)) context.lineTo(...point)
    context.stroke()
  }

  private trace() {
    const { width, height } = this.mask
    const { data } = this.mask.getContext("2d")!.getImageData(0, 0, width, height)
    const values = new Uint8Array(width * height)
    for (let i = 0; i < values.length; i++) values[i] = data[4 * i + 3]
    this.now = { width, height, values }
    this.lines = cutOutLines(this.now, width)
  }

  private finish() {
    this.trace()
    this.redraw()
    this.onChange?.(this.state)
  }

  private resize(host: HTMLElement) {
    const { clientWidth: width, clientHeight: height } = host
    const { at, room } = this
    // The middle stays in the middle.
    if (at && room.width > 0)
      this.at = { ...at, x: at.x + (width - room.width) / 2, y: at.y + (height - room.height) / 2 }
    this.room = { width, height }
    const ratio = devicePixelRatio
    for (const canvas of [this.canvas, this.veil]) {
      canvas.width = Math.max(Math.round(width * ratio), 1)
      canvas.height = Math.max(Math.round(height * ratio), 1)
    }
    this.canvas.style.width = `${width}px`
    this.canvas.style.height = `${height}px`
    this.draw()
  }

  private redraw() {
    this.frame ||= requestAnimationFrame(() => {
      this.frame = 0
      this.draw()
    })
  }

  private draw() {
    const { scale, x, y } = this.window
    const place = [x, y, scale * this.mask.width, scale * this.mask.height] as const
    const [context, veil] = [this.canvas.getContext("2d")!, this.veil.getContext("2d")!]
    for (const layer of [context, veil]) {
      layer.setTransform(devicePixelRatio, 0, 0, devicePixelRatio, 0, 0)
      layer.clearRect(0, 0, this.room.width, this.room.height)
    }
    context.drawImage(this.photo, ...place)
    veil.globalCompositeOperation = "source-over"
    veil.fillStyle = PALE
    veil.fillRect(...place)
    veil.globalCompositeOperation = "destination-out"
    veil.drawImage(this.mask, ...place)
    context.drawImage(this.veil, 0, 0, this.room.width, this.room.height)
    drawLines(context, this.lines, [], this.window)
    this.drawBrush(context)
  }

  private drawBrush(context: CanvasRenderingContext2D) {
    if (!this.brush || this.isMoving) return
    const { x, y } = this.brush
    const arm = Math.min(5, this.size / 4)
    context.beginPath()
    context.arc(x, y, this.size / 2, 0, 2 * Math.PI)
    context.moveTo(x - arm, y)
    context.lineTo(x + arm, y)
    if (this.isAdding) {
      context.moveTo(x, y - arm)
      context.lineTo(x, y + arm)
    }
    context.lineCap = "round"
    for (const [color, width] of [
      [INK, 4],
      ["#ffffff", 1.75],
    ] as const) {
      context.strokeStyle = color
      context.lineWidth = width
      context.stroke()
    }
  }

  private get isAdding(): boolean {
    return this.stroke?.adds ?? this.adds !== this.isSwapped
  }

  private zoomAt(x: number, y: number, by: number) {
    this.at = zoomed(this.window, x, y, by, this.mask, this.room)
    this.redraw()
  }

  private move(x: number, y: number) {
    const { window } = this
    this.at = { ...window, x: window.x + x, y: window.y + y }
    this.redraw()
  }

  private begin() {
    if (!this.brush) return
    const { scale } = this.window
    this.stroke = { edit: "stroke", adds: this.isAdding, width: this.size / scale, points: [] }
    this.follow()
  }

  /** Takes the stroke to where the brush is. */
  private follow() {
    const { stroke, brush, window } = this
    if (!stroke || !brush) return
    stroke.points.push([(brush.x - window.x) / window.scale, (brush.y - window.y) / window.scale])
    this.paint(stroke, stroke.points.length - 1)
    this.redraw()
  }

  /** Forgets the stroke that has just begun. */
  private takeBack() {
    if (!this.stroke) return
    this.stroke = null
    this.brush = null
    this.repaint()
    this.redraw()
  }

  private end() {
    const { stroke } = this
    if (!stroke) return
    this.stroke = null
    this.edits = [...this.edits, stroke]
    this.finish()
  }

  private listen(signal: AbortSignal) {
    const { canvas } = this
    const placeOf = (event: MouseEvent) => {
      const { left, top } = canvas.getBoundingClientRect()
      return { x: event.clientX - left, y: event.clientY - top }
    }
    let grip: { x: number; y: number } | null = null
    const fingers = new Fingers()
    canvas.addEventListener(
      "pointerdown",
      (event) => {
        canvas.setPointerCapture(event.pointerId)
        if (event.pointerType === "touch" && fingers.set(event.pointerId, placeOf(event)) > 1) {
          // The first one had no time to paint anything on purpose.
          this.takeBack()
          return
        }
        if (this.stroke || grip) return
        this.isSwapped = event.altKey
        if (event.button !== 0 || this.isMoving) {
          grip = placeOf(event)
          return
        }
        this.brush = placeOf(event)
        this.begin()
      },
      { signal },
    )
    canvas.addEventListener(
      "pointermove",
      (event) => {
        const pinch = fingers.move(event.pointerId, placeOf(event))
        if (pinch) {
          this.move(pinch.right, pinch.down)
          return this.zoomAt(pinch.x, pinch.y, pinch.by)
        }
        // One of two fingers is still there. It doesn't begin to paint.
        if (event.pointerType === "touch" && !this.stroke) return
        if (grip) {
          const place = placeOf(event)
          this.move(place.x - grip.x, place.y - grip.y)
          grip = place
          return
        }
        this.isSwapped = event.altKey
        // Between two pictures a fast hand has been in several places. On other computers, the browser doesn't tell them.
        const events = (this.stroke && event.getCoalescedEvents?.()) || []
        for (const each of events.length > 0 ? events : [event]) {
          this.brush = placeOf(each)
          this.follow()
        }
        this.redraw()
      },
      { signal },
    )
    const letGo = (event: PointerEvent) => {
      fingers.delete(event.pointerId)
      if (event.pointerType === "touch") this.brush = null
      grip = null
      this.end()
    }
    canvas.addEventListener("pointerup", letGo, { signal })
    canvas.addEventListener("pointercancel", letGo, { signal })
    canvas.addEventListener("pointerleave", () => ((this.brush = null), this.redraw()), { signal })
    canvas.addEventListener("contextmenu", (event) => event.preventDefault(), { signal })
    canvas.addEventListener(
      "wheel",
      (event) => {
        event.preventDefault()
        const { x, y } = placeOf(event)
        this.zoomAt(x, y, wheelZoom(event))
      },
      { signal, passive: false },
    )
    this.listenToKeys(signal)
  }

  private listenToKeys(signal: AbortSignal) {
    const { canvas } = this
    const setMoving = (isMoving: boolean) => {
      this.isMoving = isMoving
      canvas.style.cursor = isMoving ? "grab" : "none"
      this.redraw()
    }
    window.addEventListener(
      "keydown",
      (event) => {
        if (event.key === "Alt") {
          this.isSwapped = true
          this.redraw()
        }
        // Above the photo, Space belongs to it, even if a button has the focus.
        if (event.key === " " && (this.brush || this.isMoving) && !this.stroke) {
          event.preventDefault()
          event.stopPropagation()
          setMoving(true)
        }
      },
      { signal, capture: true },
    )
    window.addEventListener(
      "keyup",
      (event) => {
        if (event.key === "Alt") {
          this.isSwapped = false
          this.redraw()
        }
        if (event.key === " " && this.isMoving) {
          event.preventDefault()
          event.stopPropagation()
          setMoving(false)
        }
      },
      { signal, capture: true },
    )
    window.addEventListener("blur", () => ((this.isSwapped = false), setMoving(false)), { signal })
    const ways: Record<string, [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    }
    // Without a mouse: the arrow keys move the brush, and it paints as long as Return is pressed.
    canvas.addEventListener(
      "keydown",
      (event) => {
        const way = ways[event.key]
        if (event.metaKey || event.ctrlKey) return
        if (way) this.step(way)
        else if (event.key === "Enter") !event.repeat && !this.stroke && this.begin()
        else if (event.key === "+" || event.key === "=") this.zoom(1.25)
        else if (event.key === "-") this.zoom(0.8)
        else return
        event.preventDefault()
      },
      { signal },
    )
    canvas.addEventListener("keyup", ({ key }) => key === "Enter" && this.end(), { signal })
    canvas.addEventListener(
      "focus",
      () => {
        if (!canvas.matches(":focus-visible")) return
        this.brush ??= { x: this.room.width / 2, y: this.room.height / 2 }
        this.redraw()
      },
      { signal },
    )
    canvas.addEventListener("blur", () => ((this.brush = null), this.end(), this.redraw()), { signal })
  }

  /** Moves the brush by the keyboard. Where it would leave the room, the photo comes along. */
  private step([right, down]: [number, number]) {
    const { width, height } = this.room
    const { x, y } = this.brush ?? { x: width / 2, y: height / 2 }
    const by = Math.max(STEP * this.size, 2)
    const wanted = { x: x + right * by, y: y + down * by }
    const brush = { x: Math.min(Math.max(wanted.x, 0), width), y: Math.min(Math.max(wanted.y, 0), height) }
    this.brush = brush
    this.move(brush.x - wanted.x, brush.y - wanted.y)
    this.follow()
  }
}

async function shapeOf(blob: Blob): Promise<Shape> {
  const grey = await readGrey(blob)
  const { width, height, values } = grey
  const pixels = new ImageData(width, height)
  new Uint32Array(pixels.data.buffer).forEach((_, i, all) => (all[i] = 0xffffff + values[i] * 2 ** 24))
  const picture = new OffscreenCanvas(width, height)
  picture.getContext("2d")!.putImageData(pixels, 0, 0)
  return { grey, picture }
}
