import { cn } from "cn"
import { ChevronLeftIcon, ChevronRightIcon, ScanIcon } from "lucide-react"
import { useState, type ReactNode } from "react"

import { Button } from "@/components/ui/button"
import { Slider } from "@/components/ui/slider"
import { useBench } from "@/project/bench"
import { PANE } from "@/project/pane"
import type { OnStage } from "@/project/room"
import { Ring, type PhotoView } from "@/stage"
import { useTexts } from "@/texts"
import { differencesIn } from "./match"
import { differenceWords } from "./words"

/** What the photo view shows: the figure over the photo, seen from where it was taken, and rings where both differ. */
export function usePhotoView(): OnStage {
  const { facts, scene, chosen, open, isAtModel } = useBench()
  const t = useTexts()
  const [fade, setFade] = useState(0.35)
  if (scene?.view !== "photo") return {}
  const { id } = scene.photo
  return {
    photo: scene.photo,
    fade,
    controls: <Controls photo={scene.photo} hasFigure={!!scene.mesh} fade={fade} onFade={setFade} />,
    // On the way to another 3D model, only the outline counts.
    children: (isAtModel ? [] : differencesIn(facts, id)).map((difference, i) => {
      const { title, ring } = differenceWords(difference, t)
      return (
        <Ring
          key={`${id} ${i}`}
          at={difference.at}
          inPhoto={difference.in_photo_px}
          radius={difference.size_mm / 2}
          tone={difference.is_sure ? "problem" : "warning"}
          guess={!difference.is_sure}
          label={ring}
          name={title}
          chosen={!!chosen && "photo" in chosen && chosen.photo === id && chosen.difference === i}
          onClick={() => open({ photo: id, difference: i })}
        />
      )
    }),
  }
}

interface ControlsProps {
  photo: PhotoView
  hasFigure: boolean
  fade: number
  onFade: (fade: number) => void
}

const PART = cn(PANE, "flex items-center text-xs")

/** What the lines are, how much of the figure covers the photo, and the way to the other photos. */
function Controls({ photo, hasFigure, fade, onFade }: ControlsProps) {
  const { facts, show, stage } = useBench()
  const { common, photo: words } = useTexts()
  const { photos } = facts
  const number = photos.findIndex(({ id }) => id === photo.id)
  const turnTo = (by: number) => show("photo", photos[(number + by + photos.length) % photos.length].id)
  return (
    <div className="pointer-events-none! flex flex-1 flex-wrap items-center justify-center gap-2 *:pointer-events-auto">
      {photo.lines.length > 0 && (
        <div className={cn(PART, "gap-3 px-3 py-2 narrow:hidden")}>
          <Line className="border-white outline outline-mark-ink/75">{words.lines.photo}</Line>
          {photo.lines.some(({ sure }) => !sure) && (
            <Line className="border-dashed border-mark-ink dark:border-white">{words.lines.unsure}</Line>
          )}
          {hasFigure && <Line className="border-[#c5301f]">{words.lines.figure}</Line>}
        </div>
      )}
      {hasFigure && (
        <div className={cn(PART, "w-68 gap-3 px-3 py-2 narrow:h-11 narrow:w-60 narrow:py-0")}>
          {common.view.photo}
          <Slider
            value={[fade]}
            max={1}
            step={0.01}
            onValueChange={(value) => onFade([value].flat()[0])}
            aria-label={words.fade}
          />
          {common.view.figure}
        </div>
      )}
      <div className={cn(PART, "p-0.5")}>
        {photos.length > 1 && (
          <>
            <Button size="icon-sm" variant="ghost" aria-label={words.previous} onClick={() => turnTo(-1)}>
              <ChevronLeftIcon />
            </Button>
            <span className="px-1" aria-live="polite">
              {words.position(number + 1, photos.length)}
            </span>
            <Button size="icon-sm" variant="ghost" aria-label={words.next} onClick={() => turnTo(1)}>
              <ChevronRightIcon />
            </Button>
          </>
        )}
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label={words.all}
          title={words.all}
          onClick={() => stage?.showAllOfPhoto()}
        >
          <ScanIcon />
        </Button>
      </div>
    </div>
  )
}

function Line({ className, children }: { className: string; children: ReactNode }) {
  return (
    <span className="flex items-center gap-1.5">
      <i aria-hidden className={cn("w-4 border-t-2", className)} /> {children}
    </span>
  )
}
