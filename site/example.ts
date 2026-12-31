/**
 * The example to click through. All words stand in the page itself, which tells the same story with pictures if there is no
 * JavaScript or no 3D. This makes a room for the figure out of the app's own stage, and one open step beside it.
 */
import type { CameraFact, Cost, FilamentFact, FromPhoto, Problem } from "@/engine"
import { isBesidePhoto } from "@/colours/side"
import { closeUp, fitted } from "@/stage/window"
import { cutOutLines, type Line } from "@/stage/outline"
import { readGrey } from "@/stage/photo"
import { Stage, type PhotoView } from "@/stage/stage"
import type { Side } from "@/stage/camera"
import { repair as german } from "@/texts/de/repair"
import { repair as english } from "@/texts/en/repair"
import { formats } from "@/texts/formats"
import facts from "./example/example.json"
import few from "./example/few.bin?url"
import full from "./example/full.bin?url"
import outline from "./example/outline.png?url"
import photo from "./example/photo.jpg?url"
import repaired from "./example/repaired.bin?url"
import subject from "./example/subject.bin?url"
import weak from "./example/weak.bin?url"
import { unpack, type Figure } from "./packed"

/** What `make-example.ts` has taken from the app. */
export interface Example {
  height_mm: number
  photo: {
    size_px: [number, number]
    /** Left, top, width and height. */
    subject_px: [number, number, number, number]
    camera: CameraFact
    error_mm: number
  }
  check: {
    base_top_mm: number
    accuracy_mm: number
    problems: Extract<Problem, { problem: "thin_leg" | "thin_part" }>[]
    thinnest_after_mm: number
  }
  name_top_mm: number
  few: { filaments: FilamentFact[]; base: number; cost: Cost }
  full: { base: string }
  from_photo: FromPhoto
}
const example = facts as unknown as Example

/** Animals usually look to the right in a photo, and the views count on that. This penguin looks at the camera. */
const FACING = -90

const FIGURES = { subject, weak, repaired, few, full }
const loaded = new Map<string, Promise<unknown>>()

/** Loads something once. After a failure, the next click tries again. */
function once<T>(name: string, load: () => Promise<T>): Promise<T> {
  const known = loaded.get(name) ?? load()
  loaded.set(name, known)
  known.catch(() => loaded.delete(name))
  return known as Promise<T>
}

async function get(url: string): Promise<Response> {
  const reply = await fetch(url)
  if (!reply.ok) throw new Error(`${url}: ${reply.status}`)
  return reply
}

const figure = (name: keyof typeof FIGURES): Promise<Figure> =>
  once(name, async () => {
    const { body } = await get(FIGURES[name])
    return unpack(await new Response(body!.pipeThrough(new DecompressionStream("gzip"))).arrayBuffer())
  })

/** The figure without a base, on the ground. For the photo, it stays where its base would have it. */
const onGround = () =>
  once("on ground", async () => {
    const { mesh } = await figure("subject")
    const [low, high] = [mesh.low, mesh.high]
    const positions = mesh.positions.map((value, i) => (i % 3 === 2 ? value - low[2] : value))
    return { ...mesh, positions, low: [low[0], low[1], 0], high: [high[0], high[1], high[2] - low[2]] } as typeof mesh
  })

const lines = (): Promise<Line[]> =>
  once("lines", async () => cutOutLines(await readGrey(await (await get(outline)).blob()), example.photo.size_px[0]))

const [root] = document.getElementsByClassName("example") as HTMLCollectionOf<HTMLElement>
const all = <E extends HTMLElement>(what: string) => [...root.querySelectorAll<E>(what)]
const one = <E extends HTMLElement>(what: string) => root.querySelector<E>(what)!
const isGerman = document.documentElement.lang === "de"
const { thick, thinnerThan } = isGerman ? german : english
const { mm } = formats(isGerman ? "de" : "en-GB")

type Step = "photo" | "model" | "compare" | "repair" | "base" | "colours"
type Look = "one" | "few" | "full"

const steps = all("[data-step]")
const note = one(".note")
const host = one(".stage")
const fade = one<HTMLInputElement>("#fade")

let stage: Stage
let step: Step = "photo"
let isStrong = false
let look: Look = "full"
/** The latest wish. Whatever has loaded for an earlier one isn't shown any more. */
let wish = 0

/** From where the photo shows the figure. */
const [x, y, z] = example.from_photo.from!
const seen = { turn: (Math.atan2(x, -y) * 180) / Math.PI, tilt: (Math.asin(z) * 180) / Math.PI }

/**
 * The whole photo. On a phone, it shows its subject and little else. This is done again whenever the room gets another size: in
 * Safari it has none before the styles are there.
 */
function layPhoto() {
  const [left, top, width, height] = example.photo.subject_px
  const room = { width: host.clientWidth, height: host.clientHeight }
  const [w, h] = example.photo.size_px
  if (room.width > 640) return stage.layPhoto("photo", fitted({ width: w, height: h }, room))
  // `closeUp` leaves room for the app's buttons, which aren't there.
  const free = Math.min(room.width - 64, room.height - 128)
  const around = Math.max((width / room.width) * free, (height / (room.height - 40)) * free) / 1.9
  stage.layPhoto("photo", closeUp([left + width / 2, top + height / 2], around, { width: w, height: h }, room))
}

async function photoView(hasFigure: boolean): Promise<PhotoView> {
  const [width, height] = example.photo.size_px
  const camera = hasFigure ? example.photo.camera : null
  return { id: "photo", url: photo, size: { width, height }, camera, lines: await lines() }
}

/** Each step loads what it needs and then shows all of it in one go. */
const SHOW: Record<Step, () => Promise<() => void>> = {
  photo: async () => {
    const view = await photoView(false)
    return () => {
      stage.behind(view)
      stage.show(null)
      layPhoto()
    }
  },
  model: async () => {
    const mesh = await onGround()
    return () => {
      stand(mesh)
      stage.lookFrom(seen.turn, seen.tilt)
    }
  },
  compare: async () => {
    const [view, { mesh }] = await Promise.all([photoView(true), figure("subject")])
    return () => {
      stage.behind(view)
      show3d(mesh)
      stage.fade(fade.valueAsNumber)
      layPhoto()
    }
  },
  repair: async () => {
    const [before, after] = await Promise.all([figure("weak"), figure("repaired")])
    return () => {
      const { problems, base_top_mm } = example.check
      stand(isStrong ? after.mesh : before.mesh)
      if (isStrong) stage.compare(before.mesh, base_top_mm)
      else for (const it of problems) ring(it.at, it.problem === "thin_leg" ? thick(mm(it.diameter_mm)) : thinnerThan(mm(it.wanted_mm)))
      stage.lookFrom(seen.turn, seen.tilt)
    }
  },
  base: async () => {
    const { mesh } = await figure("few")
    return () => {
      stand(mesh)
      stage.letters(example.name_top_mm)
      stage.lookFrom(-6, 26)
    }
  },
  colours: async () => {
    const { mesh, points } = await figure(look === "full" ? "full" : "few")
    return () => {
      stand(mesh)
      const colours = example.few.filaments.map((it) => it.shown)
      if (look === "few") stage.dye({ colours, points, base: colours[example.few.base - 1] })
      if (look === "full") stage.dye({ colours: [], points, base: example.full.base })
      stage.letters(look === "one" ? example.name_top_mm : null)
      if (shown !== "colours") stage.lookFrom(-10, 16)
    }
  },
}

/** What the room shows now. */
let shown: Step | null = null
let rings: (() => void)[] = []

type Mesh = Parameters<Stage["show"]>[0]

function stand(mesh: Mesh) {
  stage.behind(null)
  show3d(mesh)
}

/** Shows a grey figure. The stage would keep the colours of the last one. */
function show3d(mesh: Mesh) {
  stage.show(mesh)
  stage.dye(null)
  stage.letters(null)
}

/** A ring as in the app. The words of the step say the same. */
function ring(at: [number, number, number], label: string) {
  const element = document.createElement("div")
  element.className = "ring"
  element.ariaHidden = "true"
  element.append(document.createElement("i"), Object.assign(document.createElement("span"), { textContent: label }))
  element.lastElementChild!.setAttribute("data-label", "")
  host.append(element)
  const stop = stage.follow(element, { at })
  rings.push(() => (stop(), element.remove()))
}

async function show() {
  const mine = ++wish
  root.dataset.at = step
  root.toggleAttribute("data-strong", isStrong)
  root.dataset.look = look
  const wait = setTimeout(() => (root.dataset.state = "loading"), 250)
  try {
    const draw = await SHOW[step]()
    if (mine !== wish) return
    for (const stop of rings) stop()
    rings = []
    draw()
    shown = step
    root.dataset.state = "ready"
    tellSide()
  } catch (error) {
    if (mine === wish) root.dataset.state = "failed"
    console.error(error)
  } finally {
    clearTimeout(wait)
  }
}

/** Says so while somebody looks at a side that the photo doesn't show. */
function tellSide() {
  const isGuess = shown === "model" || (shown === "colours" && look !== "one")
  note.hidden = !isGuess || !isBesidePhoto(stage.side, [x, y, z])
}

function open(next: Step, hasFocus = false) {
  step = next
  for (const item of steps) {
    const isOpen = item.dataset.step === step
    const button = item.querySelector("button")!
    button.setAttribute("aria-expanded", String(isOpen))
    item.toggleAttribute("data-open", isOpen)
    if (isOpen && hasFocus) button.focus({ preventScroll: true })
  }
  void show()
}

function begin() {
  stage = new Stage(host)
  stage.canvas.setAttribute("aria-label", host.dataset.label!)
  // The page scrolls under a finger and under the wheel. Sideways, a finger turns the figure, and two of them zoom.
  stage.canvas.style.touchAction = "pan-y"
  one(".room").addEventListener("wheel", (event) => event.ctrlKey || event.stopPropagation(), { capture: true })
  stage.onSide = tellSide
  new ResizeObserver(() => (shown === "photo" || shown === "compare") && layPhoto()).observe(host)

  for (const item of steps) {
    const title = item.querySelector("h3")!
    const body = item.querySelector<HTMLElement>(".body")!
    const button = document.createElement("button")
    button.type = "button"
    button.setAttribute("aria-controls", (body.id = `step-${item.dataset.step}`))
    button.append(...title.childNodes)
    title.append(button)
    button.addEventListener("click", () => open(item.dataset.step as Step))
  }
  for (const button of all("[data-go]")) button.addEventListener("click", () => open(button.dataset.go as Step, true))
  for (const button of all("[data-side]")) {
    button.addEventListener("click", () => stage.look(button.dataset.side as Side, FACING))
  }
  fade.addEventListener("input", () => stage.fade(fade.valueAsNumber))
  one("#strengthen").addEventListener("click", () => ((isStrong = true), void show(), one("#take-back").focus()))
  one("#take-back").addEventListener("click", () => ((isStrong = false), void show(), one("#strengthen").focus()))
  for (const input of all<HTMLInputElement>("[name=look]")) {
    if (input.checked) look = input.value as Look
    input.addEventListener("change", () => ((look = input.value as Look), void show()))
  }
  one(".again").addEventListener("click", () => void show())
  open("photo")
  // The next step is most likely the next click.
  void onGround().catch(() => {})
}

for (const button of document.querySelectorAll<HTMLElement>("[data-copy]")) {
  // Only pages with a secure address may write there.
  button.hidden = !navigator.clipboard
  button.addEventListener("click", async () => {
    await navigator.clipboard.writeText(document.getElementById(button.dataset.copy!)!.textContent!.trim())
    const before = button.textContent
    button.textContent = button.dataset.done!
    setTimeout(() => (button.textContent = before), 2000)
  })
}

// The menu of the phone knows the way to the Mac. Where it is missing, the link starts a mail.
document.querySelector(".button.on-phone")!.addEventListener("click", (event) => {
  if (!navigator.share) return
  event.preventDefault()
  // Closing the menu again is no fault.
  navigator.share({ title: "Miniaturist", url: new URL("#install", location.href).href }).catch(() => {})
})

if (document.documentElement.classList.contains("live")) {
  try {
    begin()
  } catch (error) {
    // No 3D after all: the page tells its story with pictures.
    console.error(error)
    document.documentElement.classList.remove("live")
  }
}
