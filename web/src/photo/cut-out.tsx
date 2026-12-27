import { cn } from "cn"
import { MinusIcon, PlusIcon, RotateCcwIcon, ScanIcon, Undo2Icon } from "lucide-react"
import { useEffect, useRef, useState } from "react"

import { Button } from "@/components/ui/button"
import { Slider } from "@/components/ui/slider"
import { Spinner } from "@/components/ui/spinner"
import { Toggle } from "@/components/ui/toggle"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { usePicture } from "@/pictures"
import { useBench } from "@/project/bench"
import { Foot, StepBody } from "@/project/foot"
import { PANE } from "@/project/pane"
import { useTexts } from "@/texts"
import type { Easel } from "./easel"
import { cropTo } from "./edits"
import type { Painting } from "./painting"

/** Instead of the steps, as long as somebody corrects a cut-out: the subjects that were found, and the brush. */
export function CutOutPanel({ photo, easel, state, save, leave }: Painting) {
  const { working } = useBench()
  const t = useTexts()
  const { photo: words } = t
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() !== "z" || !(event.metaKey || event.ctrlKey) || event.shiftKey) return
      event.preventDefault()
      easel?.undo()
    }
    window.addEventListener("keydown", press)
    return () => window.removeEventListener("keydown", press)
  }, [easel])
  // The button that led here is gone, so the keyboard begins at the top.
  const title = useRef<HTMLHeadingElement>(null)
  useEffect(() => title.current?.focus(), [])
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-labelledby="cut-out">
      <StepBody className="flex flex-col gap-5 pt-4 *:shrink-0 narrow:gap-3">
        {/* On a phone, the tools come first. */}
        <div className="narrow:contents">
          <h2 ref={title} id="cut-out" tabIndex={-1} className="text-md font-medium outline-none">
            {words.cutOutTitle}
          </h2>
          <p className="truncate text-xs text-muted-foreground narrow:hidden">{photo.original}</p>
          <p className="mt-2 text-pretty narrow:order-1 narrow:mt-0 narrow:text-xs narrow:text-muted-foreground">
            {words.cutOutHow}
          </p>
        </div>
        {easel && state && (
          <>
            {photo.subjects.length > 1 && (
              <Subjects
                photo={photo}
                chosen={state.subjects}
                onToggle={(number, adds) => easel.add({ edit: "subject", number, adds })}
              />
            )}
            <Brush easel={easel} />
            <div className="flex flex-wrap gap-2">
              <Button variant="outline" disabled={!state.canUndo} onClick={() => easel.undo()}>
                <Undo2Icon /> {words.undoStroke}
              </Button>
              <Button
                variant="outline"
                disabled={!state.canStartAgain}
                onClick={() => easel.add({ edit: "start_again" })}
              >
                <RotateCcwIcon /> {words.startAgain}
              </Button>
            </div>
            <div className="space-y-1.5 text-xs text-pretty text-muted-foreground narrow:order-1">
              <p className="touch:hidden">{words.move}</p>
              <p className="hidden touch:block">{words.moveByFinger}</p>
              {state.isUnsure && <p>{words.dashed}</p>}
            </div>
          </>
        )}
      </StepBody>
      <Foot>
        {state?.isEmpty && <p className="text-xs text-muted-foreground">{words.isEmpty}</p>}
        <Button size="lg" className="w-full" disabled={!state?.isChanged || state.isEmpty || !!working} onClick={save}>
          {words.useCutOut}
        </Button>
        <Button variant="ghost" className="w-full" onClick={leave}>
          {t.files.leaveAsItWas}
        </Button>
      </Foot>
    </section>
  )
}

interface SubjectsProps {
  photo: Painting["photo"]
  chosen: number[]
  onToggle: (number: number, adds: boolean) => void
}

function Subjects({ photo, chosen, onToggle }: SubjectsProps) {
  const { facts } = useBench()
  const { photo: words } = useTexts()
  const picture = usePicture(`${facts.project}/photos/${photo.id}`)
  return (
    <div role="group" aria-label={words.subjects}>
      <h3 className="mb-1.5 font-medium">{words.subjects}</h3>
      <div className="flex flex-wrap gap-2">
        {photo.subjects.map(({ number, box_px }) => (
          <Toggle
            key={number}
            pressed={chosen.includes(number)}
            onPressedChange={(isIn) => onToggle(number, isIn)}
            aria-label={words.subject(number)}
            title={words.subject(number)}
            className="relative size-18 overflow-hidden border-2 border-transparent bg-muted p-0 opacity-50 hover:opacity-80 aria-pressed:border-primary aria-pressed:opacity-100"
          >
            {picture && (
              <img src={picture} alt="" className="absolute max-w-none" style={cropTo(box_px, photo.size_px)} />
            )}
          </Toggle>
        ))}
      </div>
    </div>
  )
}

function Brush({ easel }: { easel: Easel }) {
  const { photo: words } = useTexts()
  const [adds, setAdds] = useState(easel.adds)
  const [size, setSize] = useState(easel.size)
  useEffect(() => {
    easel.adds = adds
    easel.size = size
  }, [easel, adds, size])
  return (
    <div className="space-y-4 narrow:space-y-2">
      <div>
        <ToggleGroup
          aria-label={words.brush}
          variant="outline"
          spacing={0}
          className="w-full"
          value={[adds ? "add" : "take"]}
          onValueChange={([tool]) => tool && setAdds(tool === "add")}
        >
          <ToggleGroupItem value="add" className="flex-1 aria-pressed:bg-accent">
            <PlusIcon /> {words.add}
          </ToggleGroupItem>
          <ToggleGroupItem value="take" className="flex-1 aria-pressed:bg-accent">
            <MinusIcon /> {words.takeAway}
          </ToggleGroupItem>
        </ToggleGroup>
        <p className="mt-1.5 text-xs text-muted-foreground touch:hidden">{words.swap}</p>
      </div>
      <div className="space-y-3 narrow:flex narrow:items-center narrow:gap-4 narrow:space-y-0">
        <h3 className="shrink-0 font-medium">{words.brushSize}</h3>
        <Slider
          aria-label={words.brushSize}
          min={4}
          max={200}
          value={[size]}
          onValueChange={(value) => setSize([value].flat()[0])}
        />
      </div>
    </div>
  )
}

/** The photo to paint on. It lies over the figure's room, which stays as it is underneath. */
export function CutOutRoom({ easel }: Painting) {
  const { photo: words, common } = useTexts()
  const host = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!easel) return
    easel.show(host.current!)
    easel.canvas.setAttribute("role", "img")
    easel.canvas.setAttribute("aria-label", words.easel)
  }, [easel, words])
  return (
    <div className="absolute inset-0 bg-stage">
      <div
        ref={host}
        className="size-full overflow-hidden [&>canvas]:outline-none [&>canvas:focus-visible]:ring-3 [&>canvas:focus-visible]:ring-ring [&>canvas:focus-visible]:ring-inset"
      />
      {easel ? (
        <div className={cn(PANE, "absolute right-3 bottom-3 flex p-0.5")}>
          <Button
            size="icon-sm"
            variant="ghost"
            title={words.zoomOut}
            aria-label={words.zoomOut}
            onClick={() => easel.zoom(0.7)}
          >
            <MinusIcon />
          </Button>
          <Button
            size="icon-sm"
            variant="ghost"
            title={words.zoomIn}
            aria-label={words.zoomIn}
            onClick={() => easel.zoom(1.4)}
          >
            <PlusIcon />
          </Button>
          <Button
            size="icon-sm"
            variant="ghost"
            title={words.all}
            aria-label={words.all}
            onClick={() => easel.showAll()}
          >
            <ScanIcon />
          </Button>
        </div>
      ) : (
        <p className="absolute inset-0 grid animate-in place-items-center delay-300 fill-mode-both fade-in">
          <span className="flex items-center gap-2 text-sm">
            <Spinner /> {common.view.loading}
          </span>
        </p>
      )}
    </div>
  )
}
