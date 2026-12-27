import { cn } from "cn"
import { ScanIcon } from "lucide-react"
import { useEffect, useState, type ReactNode } from "react"

import { useAsked } from "@/agents/asked"
import { News } from "@/agents/news"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { useBaseView } from "@/base/on-figure"
import { useColoursView } from "@/colours/on-figure"
import { isBesidePhoto } from "@/colours/side"
import { viewsOf, type View } from "@/next"
import { turnToFront } from "@/photo/match"
import { usePhotoView } from "@/photo/photo-view"
import { useRepairView } from "@/repair/repair-view"
import { Pin, Ring, StageView, type Side, type StageViewProps } from "@/stage"
import { useTexts } from "@/texts"
import { useBench } from "./bench"
import { PANE } from "./pane"
import { useCompared } from "./scene"

/** What a view adds to the stage, and its controls at the lower edge of the room instead of the named sides. */
export type OnStage = Partial<StageViewProps> & { controls?: ReactNode }

/** The figure's room: the stage, the switch between its views, and what belongs to each of them. */
export function Room() {
  const { facts, step, scene, trial, isLoading, setStage, shown, working, isTurningUp, isAtModel } = useBench()
  const repair = useRepairView()
  const base = useBaseView()
  const colours = useColoursView()
  const photo = usePhotoView()
  const onFigure = step === "base" ? base : step === "colours" ? colours : repair
  const mine = scene?.view === "photo" ? photo : scene?.view === "figure" ? onFigure : undefined
  const { controls, children, ...stage } = mine ?? {}
  const [isColored, setColored] = useState(false)
  const asked = useAsked(facts.project)?.asks.before
  const compared = useCompared(facts.project, scene, asked)
  // Whoever moves the base or the name has seen what changes, and red and blue would hide the colours.
  const isSeen = (step === "base" || step === "colours") && !asked && facts.history.findLast(({ undone }) => !undone)?.by.kind === "person"
  // Beside other colours, nobody would see the marks of the check.
  const dye = scene?.view === "figure" && step !== "repair" ? scene.dye : null
  const { base: ofBase, name: ofName, full } = facts.colours ?? {}
  const isOtherColour = !!dye && (!!full || ofBase !== ofName)
  const hasLetters = scene?.view === "figure" && !!scene.standing?.name
  const top = hasLetters && !isOtherColour ? scene.baseTop + scene.standing!.name!.relief_mm : null
  return (
    <>
      <StageView
        label={facts.name}
        mesh={scene?.mesh ?? null}
        raw={scene?.view === "raw"}
        before={isSeen ? null : compared}
        onCompared={setColored}
        dye={dye}
        letters={top}
        preview={scene?.view === "figure" ? trial?.preview : null}
        beginAt={turnToFront(facts)?.from}
        onReady={setStage}
        {...stage}
      >
        {children}
        {scene?.view === "raw" && !isTurningUp && <LeftOut />}
        {shown.map((at, i) => (
          <Pin key={i} at={at} />
        ))}
      </StageView>
      <div className="pointer-events-none absolute inset-x-3 top-3 flex flex-col items-center gap-2 *:pointer-events-auto">
        {!isAtModel && <ViewSwitch />}
        <Note />
        <News />
        {isLoading && !working && <Loading />}
      </div>
      <div className="pointer-events-none absolute inset-x-3 bottom-3 flex flex-wrap items-end justify-end gap-2 *:pointer-events-auto">
        {isColored && <Legend />}
        {dye && !isColored && <GuessedSide />}
        {controls ?? (scene?.mesh && <Sides />)}
      </div>
    </>
  )
}

/** The longest part of the raw model that the figure lacks. */
function LeftOut() {
  const { facts } = useBench()
  const t = useTexts()
  const left = facts.notes.find((it) => it.note === "loose_parts")
  if (!left) return null
  const length = t.mm(left.length_mm)
  return (
    <Ring
      at={left.in_model}
      tone="warning"
      label={t.repair.leftOut(length)}
      name={t.repair.notes.looseParts(left.count, length)}
    />
  )
}

function ViewSwitch() {
  const { facts, view, show } = useBench()
  const { common } = useTexts()
  const names: Record<View, string> = { figure: common.view.figure, photo: common.view.photo, raw: common.view.raw }
  const isThere = viewsOf(facts)
  return (
    <ToggleGroup
      aria-label={common.view.title}
      className={cn(PANE, "p-0.5")}
      spacing={0.5}
      size="sm"
      value={[view]}
      onValueChange={([view]) => view && show(view as View)}
    >
      {(Object.keys(names) as View[]).map((id) => (
        <ToggleGroupItem key={id} value={id} disabled={!isThere[id]} className="px-3 aria-pressed:bg-accent">
          {names[id]}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}

/** Says so while the figure on the mat isn't the one that will come out, or that should have. */
function Note() {
  const { facts, scene, trial, working, refused } = useBench()
  const { common } = useTexts()
  // What a hand has just moved stands there already.
  if (scene?.view !== "figure" || trial) return null
  const isOld = scene.figure !== facts.figure
  if (working && (working.isChange || isOld)) return <Pane>{common.view.before}</Pane>
  return isOld && refused ? <Pane>{common.view.lastGood}</Pane> : null
}

function Loading() {
  const { common } = useTexts()
  return (
    <Pane className="flex animate-in items-center gap-2 delay-300 fill-mode-both fade-in">
      <Spinner className="size-3.5" />
      {common.view.loading}
    </Pane>
  )
}

/** The colours of a change. */
function Legend() {
  const { common } = useTexts()
  return (
    <Pane className="mr-auto flex items-center gap-1.5">
      <i aria-hidden className="size-2.5 rounded-full bg-[#c23a28]" /> {common.view.cameOff}
      <i aria-hidden className="ml-2 size-2.5 rounded-full bg-[#2a64c8]" /> {common.view.wasAdded}
    </Pane>
  )
}

/** While somebody looks at a side of the figure that the photo doesn't show. */
function GuessedSide() {
  const { facts, stage } = useBench()
  const { colours } = useTexts()
  const [isBeside, setBeside] = useState(false)
  const from = facts.colours?.from_photo?.from
  const known = JSON.stringify(from)
  useEffect(() => {
    if (!stage || !from) return setBeside(false)
    const look = (side: typeof stage.side) => setBeside(isBesidePhoto(side, from))
    look(stage.side)
    stage.onSide = look
    return () => void (stage.onSide = undefined)
  }, [stage, known])
  return isBeside && <Pane className="mr-auto max-w-64 text-pretty">{colours.fromPhoto.notThis}</Pane>
}

function Sides() {
  const { facts, scene, stage } = useBench()
  const { common } = useTexts()
  // The raw model lies in its file as it came.
  const turned = scene?.view === "raw" ? 0 : facts.recipe.placement.turn
  const { side, front, back, top, all } = common.view
  return (
    <div className={cn(PANE, "flex p-0.5")}>
      {Object.entries({ side, front, back, top }).map(([id, name]) => (
        <Button
          key={id}
          className="tight:hidden"
          size="sm"
          variant="ghost"
          onClick={() => stage?.look(id as Side, turned)}
        >
          {name}
        </Button>
      ))}
      <Button size="icon-sm" variant="ghost" aria-label={all} onClick={() => stage?.look()}>
        <ScanIcon />
      </Button>
    </div>
  )
}

/** A few words that lie over the figure's room. */
function Pane({ className, children }: { className?: string; children: ReactNode }) {
  return <p className={cn(PANE, "px-3 py-1.5 text-xs", className)}>{children}</p>
}
