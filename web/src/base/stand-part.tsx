import type { FindingKind } from "@/engine"
import { Sign } from "@/parts/sign"
import { Slide } from "@/parts/slide"
import { useBench, type InputOf } from "@/project/bench"
import { useTexts } from "@/texts"
import { Advice } from "./advice"
import type { Pose } from "./pose"
import { Faults, Line, Numbers, useIsByHand } from "./section"
import { useStanding } from "./standing"
import type { Attempt } from "./trial"

/** How far a person can tip a figure, in degrees. */
const TIP = 45
/** Behind the lower side of the base, and in front of its upper side: the engine lets a figure stand no deeper, in mm. */
const [SHALLOWEST, LEFT_BELOW] = [0.3, 0.5]

/** How the figure stands on its base: whether its feet touch it, and how it is tipped and turned. */
export function StandPart() {
  const { facts, stage, trial, change, tryOut, settle, takeBack } = useBench()
  const { base: words } = useTexts()
  const { placement, base, height_mm } = facts.recipe
  const isQuiet = !useIsByHand("stand")
  const now = { ...placement, ...base, ...trial?.input } as Pose
  const slide = (name: keyof Pose, label: string, min: number, max: number) => {
    const isDepth = name === "sink_mm"
    // From the side, nobody sees how it tips sideways.
    const glance = (isLooking: boolean) => name === "tip_sideways" && stage?.glance(isLooking ? now.turn : null)
    const attempt = (value: number): Attempt =>
      name === "sink_mm"
        ? { operation: "set_base", input: { sink_mm: value } }
        : { operation: "change_settings", input: { [name]: value } as InputOf<"change_settings"> }
    return (
      <Slide
        label={label}
        unit={isDepth ? "mm" : "°"}
        value={now[name]}
        min={min}
        max={max}
        step={isDepth ? 0.1 : 1}
        isQuiet={isQuiet && name !== "turn"}
        onSlide={(value) => {
          glance(true)
          tryOut(attempt(value))
        }}
        onSettle={() => {
          glance(false)
          settle()
        }}
        onCancel={() => {
          glance(false)
          takeBack()
        }}
        onType={(value) => {
          const it = attempt(value)
          return it.operation === "set_base" ? change(it.operation, it.input) : change(it.operation, it.input)
        }}
      />
    )
  }
  const deepest = Math.floor(10 * Math.min(base.height_mm - LEFT_BELOW, height_mm / 4)) / 10
  return (
    <>
      <Verdict />
      <Numbers part="stand" title={words.adjust}>
        <div className="space-y-2.5 touch:space-y-1">
          {slide("tip_lengthwise", words.tipLengthwise, -TIP, TIP)}
          {slide("tip_sideways", words.tipSideways, -TIP, TIP)}
          {slide("turn", words.turn, -180, 180)}
          {base.shape !== "none" && slide("sink_mm", words.depth, SHALLOWEST, deepest)}
        </div>
      </Numbers>
      <Advice />
    </>
  )
}

/** Which feet touch the base, in a sentence. The figure shows the same. */
function Verdict() {
  const { facts } = useBench()
  const t = useTexts()
  const { standing, problems, isUnknown, isOff } = useStanding()
  if (!standing) return null
  if (isUnknown && !isOff) {
    return <p className="animate-in text-muted-foreground delay-300 fill-mode-both fade-in">{t.repair.checking}</p>
  }
  const isOnBase = facts.recipe.base.shape !== "none"
  const raised = standing.feet.filter(({ state }) => state === "raised").map(({ gap_mm }) => gap_mm)
  const wrong: FindingKind["problem"][] = ["foot_hangs", "not_on_feet", "beside_base"]
  const isWrong = isOff || problems.some(({ problem }) => wrong.includes(problem))
  return (
    <div aria-live="polite" className="space-y-2">
      <Faults part="stand" />
      {!isWrong && raised.length === 0 && (
        <Line tone="passed" title={(standing.is_flat ? t.base.standsFlat : t.base.allStand)(isOnBase)} />
      )}
      {raised.length > 0 && (
        <p className="flex gap-2 text-pretty">
          <Sign tone="guess" />
          {t.repair.notes.raisedFoot(t.mm(Math.max(...raised)), isOnBase)}
        </p>
      )}
    </div>
  )
}
