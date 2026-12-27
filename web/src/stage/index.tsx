import { cn } from "cn"
import { CheckIcon } from "lucide-react"
import { createContext, use, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react"

import type { Area } from "./area"
import type { Mesh, Place } from "./mesh"
import type { Preview } from "./preview"
import { Stage, type Dye, type Grip, type Outline, type PhotoView, type Spot } from "./stage"

const StageContext = createContext<Stage | null>(null)

/** An earlier figure, with the upper sides of its base and of the one now in mm, 0 without a base. */
export interface Compared {
  mesh: Mesh
  baseTop: number
  baseTopNow: number
}

export interface StageViewProps {
  /** What the picture is called, for people who can't see it. */
  label: string
  mesh: Mesh | null
  /** The mesh is a raw model in its own colours and its own unit. */
  raw?: boolean
  /** The figure as it was, to show what has changed in red and blue. */
  before?: Compared | null
  /** Hears whether there is anything in red and blue. */
  onCompared?: (isDrawn: boolean) => void
  photo?: PhotoView | null
  /** How much of the figure covers the photo, from 0 to 1. */
  fade?: number
  /** The colours of the figure. Without them it is grey. */
  dye?: Dye | null
  /** Upper side of raised letters in mm. They are drawn darker, or nobody could read them. */
  letters?: number | null
  /** Turn from which to look at first, in degrees around the figure. It may come later than the figure. */
  beginAt?: number
  /** How the figure would stand after a change that is being tried out. */
  preview?: Preview | null
  /** A line around something that a hand can move. */
  outline?: Outline | null
  /** Moves the view to a figure that has another size than the one before. Else all of it is shown. */
  onOtherSize?: () => void
  /** Finds what a hand can move at a point of the picture, in pixels. */
  gripAt?: (x: number, y: number) => Grip | null
  /** The area of a repair. */
  tint?: Area | null
  /** 1 for each point of the mesh that lies in a chosen marking, to show it. */
  marked?: Uint8Array<ArrayBuffer> | null
  /** Height of a flat cut in mm. */
  cut?: number | null
  /** A click looks for a hole that a repair with this reach in mm can close, not for the surface. */
  holeReach?: number
  /** A click on the figure; null for a click beside it. */
  onPick?: (place: Place | null) => void
  /** A click only opens something, so the pointer is a hand and no cross. */
  isPickCoarse?: boolean
  /** For what only the stage can do, such as `look` and `lookAt`. */
  onReady?: (stage: Stage | null) => void
  /** Rings and pins. Buttons belong beside the stage and not into it, or a ring could cover them. */
  children?: ReactNode
  className?: string
}

/**
 * The figure in 3D or in front of its photo. See `Stage`. The view stays the same from one figure to the next, so that one
 * sees what a repair did. With the project as its `key`, another project starts with a view of its own.
 */
export function StageView(props: StageViewProps) {
  const {
    label,
    mesh,
    raw = false,
    before,
    onCompared,
    photo,
    fade = 1,
    dye,
    letters,
    beginAt,
    preview,
    outline,
    onOtherSize,
    gripAt,
    tint,
    marked,
    cut,
    holeReach,
  } = props
  const { onPick, isPickCoarse, onReady } = props
  const host = useRef<HTMLDivElement>(null)
  const [stage, setStage] = useState<Stage | null>(null)

  useLayoutEffect(() => {
    const stage = new Stage(host.current!)
    setStage(stage)
    return () => {
      setStage(null)
      stage.dispose()
    }
  }, [])
  useEffect(() => onReady?.(stage), [stage, onReady])
  useEffect(() => {
    if (stage) stage.onOtherSize = onOtherSize
  }, [stage, onOtherSize])
  // Before `show`, which leaves the view of the figure as it is while there is a photo.
  useEffect(() => stage?.behind(photo ?? null), [stage, photo])
  useEffect(() => stage?.show(mesh, raw), [stage, mesh, raw])
  useEffect(() => {
    if (stage) onCompared?.(stage.compare(before?.mesh ?? null, before?.baseTop, before?.baseTopNow))
  }, [stage, mesh, before, onCompared])
  // After `show`, which begins with the figure as it is, and before `preview`, which draws a base in its colour.
  useEffect(() => stage?.dye(dye ?? null), [stage, mesh, dye])
  useEffect(() => stage?.preview(preview ?? null), [stage, mesh, preview])
  useEffect(() => stage?.outline(outline ?? null), [stage, outline])
  useEffect(() => {
    if (stage) stage.gripAt = gripAt
  }, [stage, gripAt])
  useEffect(() => stage?.fade(photo ? fade : 1), [stage, photo, fade])
  useEffect(() => stage?.letters(letters ?? null), [stage, letters])
  useEffect(() => {
    if (beginAt !== undefined) stage?.beginAt(beginAt)
  }, [stage, mesh, photo, beginAt])
  useEffect(() => stage?.tint(tint ?? null), [stage, tint])
  useEffect(() => stage?.mark(marked ?? null), [stage, mesh, marked])
  useEffect(() => stage?.cut(cut ?? null), [stage, cut])
  useEffect(() => stage?.canvas.setAttribute("aria-label", label), [stage, label])
  useEffect(() => {
    if (!stage) return
    stage.canvas.style.cursor = stage.cursor = onPick && !isPickCoarse ? "crosshair" : "grab"
    stage.onClick = onPick && ((x, y) => onPick(holeReach ? stage.hole(x, y, holeReach) : stage.pick(x, y)))
  }, [stage, onPick, isPickCoarse, holeReach])

  return (
    <div
      ref={host}
      className={cn(
        "relative isolate size-full overflow-hidden bg-stage [&>canvas]:outline-none [&>canvas:focus-visible]:ring-3 [&>canvas:focus-visible]:ring-ring [&>canvas:focus-visible]:ring-inset",
        props.className,
      )}
    >
      <StageContext value={stage}>{stage && props.children}</StageContext>
    </div>
  )
}

/** Keeps an element at a place on the figure. `label` says when its words change, because the stage measures them. */
function useSpot<T extends HTMLElement>({ at, inPhoto, within, radius, awayFrom }: Spot, label?: string) {
  const stage = use(StageContext)
  const element = useRef<T>(null)
  const spot = JSON.stringify({ at, inPhoto, within, radius, awayFrom })
  useLayoutEffect(() => stage?.follow(element.current!, JSON.parse(spot)), [stage, spot, label])
  return element
}

const TONES = { problem: "text-mark-problem", warning: "text-mark-warning", chosen: "text-mark-chosen" }

interface RingLook {
  /** A few words beside the ring, such as "1.1 mm thick". */
  label?: string
  /** Not measured: the ring is dashed. */
  guess?: boolean
  /** It is seen even where the figure covers the place. */
  isAlways?: boolean
}

interface RingProps extends Spot, RingLook {
  tone: keyof typeof TONES
  /** What it is, for people who can't see where it is. */
  name?: string
  chosen?: boolean
  onClick?: () => void
}

/** A ring around a problem or a difference: solid if it was measured, dashed if it is a guess. */
export function Ring({ tone, label, name, guess, chosen, onClick, ...spot }: RingProps) {
  const element = useSpot<HTMLButtonElement>(spot, label)
  return (
    <button
      ref={element}
      type="button"
      onClick={onClick}
      aria-label={name}
      aria-pressed={chosen}
      className={cn("group/ring absolute top-0 left-0 size-0 outline-none hover:z-10 aria-pressed:z-10", TONES[tone])}
    >
      <Circle label={label} guess={guess} />
    </button>
  )
}

/** A ring that only shows something. Words elsewhere say the same. */
export function Mark({ tone, label, guess, isAlways, ...spot }: Omit<RingProps, "name" | "chosen" | "onClick">) {
  const element = useSpot<HTMLDivElement>(spot, label)
  return (
    <div
      ref={element}
      aria-hidden
      className={cn("group/ring pointer-events-none absolute top-0 left-0 size-0", TONES[tone])}
    >
      <Circle label={label} guess={guess} isAlways={isAlways} />
    </div>
  )
}

function Circle({ label, guess, isAlways }: RingLook) {
  return (
    <>
      <svg
        viewBox="-1 -1 2 2"
        className={cn(
          "absolute size-[calc(2*var(--ring-radius))] -translate-1/2 overflow-visible transition-opacity",
          !isAlways && "group-data-hidden/ring:opacity-25",
        )}
      >
        <circle
          r="1"
          fill="none"
          className="hidden stroke-ring [stroke-width:16] group-focus-visible/ring:block"
          vectorEffect="non-scaling-stroke"
        />
        <circle
          r="1"
          className="fill-transparent stroke-white [stroke-width:6] group-hover/ring:[stroke-width:7] group-aria-pressed/ring:fill-current group-aria-pressed/ring:[fill-opacity:0.22]"
          vectorEffect="non-scaling-stroke"
        />
        <circle
          r="1"
          fill="none"
          stroke="currentColor"
          strokeDasharray={guess ? "5 4" : undefined}
          className="[stroke-width:2] group-hover/ring:[stroke-width:3] group-aria-pressed/ring:[stroke-width:3]"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
      {label && <Label isAlways={isAlways}>{label}</Label>}
    </>
  )
}

/** Marks the place that a person has clicked. */
export function Pin({ at }: { at: Place }) {
  const element = useSpot<HTMLDivElement>({ at })
  return (
    <div ref={element} className="group/pin pointer-events-none absolute top-0 left-0 size-0">
      <div className="absolute size-3.5 -translate-1/2 rounded-full border-2 border-white bg-mark-chosen ring-1 ring-mark-ink/25 transition-opacity group-data-hidden/pin:opacity-45" />
    </div>
  )
}

/** Stands beside its ring, on the side where it covers nothing. */
const Label = ({ isAlways, children }: { isAlways?: boolean; children: ReactNode }) => (
  <span
    data-label
    className={cn(
      "absolute rounded-sm bg-white px-1.5 py-0.5 text-2xs font-medium whitespace-nowrap ring-1 ring-mark-ink/14 transition-opacity group-data-[side=above]/ring:bottom-[calc(var(--ring-radius)+6px)] group-data-[side=above]/ring:-translate-x-1/2 group-data-[side=below]/ring:top-[calc(var(--ring-radius)+6px)] group-data-[side=below]/ring:-translate-x-1/2 group-data-[side=left]/ring:right-[calc(var(--ring-radius)+6px)] group-data-[side=left]/ring:-translate-y-1/2 group-data-[side=none]/ring:opacity-0 group-data-[side=right]/ring:left-[calc(var(--ring-radius)+6px)] group-data-[side=right]/ring:-translate-y-1/2",
      // What a hand is pulling stands there even if the figure covers the place.
      !isAlways && "group-data-hidden/ring:opacity-0",
    )}
  >
    {children}
  </span>
)

/** Says that a foot stands where it should. */
export function Held(spot: Spot) {
  const element = useSpot<HTMLDivElement>(spot)
  return (
    <div ref={element} aria-hidden className="group/held pointer-events-none absolute top-0 left-0 size-0">
      <div className="absolute grid size-5 -translate-1/2 place-items-center rounded-full border-2 border-white bg-mark-chosen text-white transition-opacity group-data-hidden/held:opacity-45">
        <CheckIcon className="size-3" strokeWidth={3} />
      </div>
    </div>
  )
}

interface HandleProps extends Spot {
  isBad?: boolean
  /** Beside it, such as "102 mm". */
  label?: string
  /** What pulling it does. */
  children?: ReactNode
}

/** Where a hand can take hold of something. `StageView.gripAt` finds it, and a field beside the figure does the same. */
export function Handle({ isBad, label, children, ...spot }: HandleProps) {
  const element = useSpot<HTMLDivElement>(spot, label)
  return (
    <div
      ref={element}
      aria-hidden
      data-handle
      className={cn(
        "group/ring pointer-events-none absolute top-0 left-0 size-0",
        isBad ? TONES.problem : TONES.chosen,
      )}
    >
      <div className="absolute grid size-6 -translate-1/2 place-items-center rounded-full border-2 border-current bg-white shadow-sm [&_svg]:size-3">
        {children}
      </div>
      {label && <Label isAlways>{label}</Label>}
    </div>
  )
}

export { carried, readMesh, type Mesh, type Place } from "./mesh"
export { readGrey } from "./photo"
export { cutOutLines, type Grey, type Line } from "./outline"
export { drawLines, INK } from "./ink"
export { fitted, wheelZoom, zoomed, type Window2D } from "./window"
export { falloff } from "./area"
export { towards, type Eye, type Side, type Size } from "./camera"
export type { Around, Flat, Preview } from "./preview"
export type { Dye, Grab, Grip, Outline, PhotoView, Spot, Stage } from "./stage"
