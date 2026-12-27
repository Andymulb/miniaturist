import { cn } from "cn"
import { useEffect, useRef } from "react"

import type { DifferenceFact, PhotoInUse } from "@/engine"
import { Link, Links } from "@/parts/links"
import { Row } from "@/parts/row"
import { Sign } from "@/parts/sign"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"
import { noteWords } from "@/repair/words"
import { differencesIn, hasCutOut, seenIn } from "./match"
import { Thumbnail } from "./thumbnail"
import { differenceWords, photoState } from "./words"

/** What the photos say about the figure: for each of them its differences, or why it tells nothing. */
export function PhotoList() {
  const { facts, scene, show, change } = useBench()
  const t = useTexts()
  const { photos, photo_match } = facts
  const shown = scene?.view === "photo" ? scene.photo.id : null
  const match = photo_match && "photos" in photo_match ? photo_match : null
  const isMissing = photos.some(({ id }) => differencesIn(facts, id).some(({ kind }) => kind === "missing"))
  const loose = facts.notes.find(({ note }) => note === "loose_parts")
  const turn = match?.turn_to_front
  return (
    <div className="space-y-4">
      <ul className="space-y-3">
        {photos.map((photo) => (
          <li key={photo.id}>
            <Photo photo={photo} isShown={photo.id === shown} isAlone={photos.length === 1} />
          </li>
        ))}
      </ul>
      {isMissing && loose && (
        <p className="px-2 text-pretty">
          {noteWords(loose, facts, t)}
          <Links>
            <Link onClick={() => show("raw")}>{t.repair.notes.showRaw}</Link>
          </Links>
        </p>
      )}
      {turn && (
        <p className="px-2 text-pretty">
          {t.photo.otherSide}
          <Links>
            <Link onClick={() => change("change_settings", { turn: turn.turn })}>{t.photo.turnToFront}</Link>
          </Links>
        </p>
      )}
      {match?.photos.some(({ camera }) => camera) && (
        <p className="px-2 text-xs text-pretty text-muted-foreground">
          {t.photo.limits} {match.depth_checked ? t.photo.severalPhotos : t.photo.onePhoto}
        </p>
      )}
    </div>
  )
}

interface PhotoProps {
  photo: PhotoInUse
  isShown: boolean
  /** Without its name and picture, because there is no other. */
  isAlone: boolean
}

function Photo({ photo, isShown, isAlone }: PhotoProps) {
  const { facts, chosen, show, paint } = useBench()
  const t = useTexts()
  const seen = seenIn(facts, photo.id)
  const { tone, title, why } = photoState(photo, facts, t)
  const differences = differencesIn(facts, photo.id)
  const isOpen = isAlone || isShown
  const isDifferenceOpen = !!chosen && "photo" in chosen && chosen.photo === photo.id
  return (
    <>
      {!isAlone && (
        <button
          type="button"
          aria-pressed={isShown}
          onClick={() => show("photo", photo.id)}
          className="flex w-full items-center gap-2.5 rounded-md px-2 py-1.5 text-left outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring aria-pressed:bg-accent"
        >
          <Thumbnail photo={photo.id} />
          <span className="min-w-0 flex-1">
            <span className="block truncate font-medium">{photo.original}</span>
            <span className="flex gap-1.5 text-xs text-muted-foreground">
              <Sign tone={tone} className="mt-px" />
              {title}
            </span>
          </span>
        </button>
      )}
      {isOpen && (
        <div className={cn(!isAlone && "mt-1")}>
          {differences.length > 0 ? (
            differences.map((difference, i) => (
              <Difference
                key={i}
                photo={photo.id}
                index={i}
                difference={difference}
                error={seen!.measurement_error_mm}
              />
            ))
          ) : (
            <p className={cn("flex gap-2.5 py-1.5 pr-2", isAlone ? "pl-2" : "pl-15.5")}>
              {isAlone && <Sign tone={tone} />}
              <span className="min-w-0 flex-1 text-pretty">
                {isAlone && <span className="block font-medium">{title}</span>}
                {why && <span className="block text-xs text-muted-foreground">{why}</span>}
              </span>
            </p>
          )}
          {!isDifferenceOpen && (
            <div className={cn("pr-2", isAlone || differences.length > 0 ? "pl-8.5" : "pl-15.5")}>
              <Link onClick={() => paint(photo.id)}>
                {hasCutOut(photo) ? t.files.correct : t.common.next.giveCutOut}
              </Link>
            </div>
          )}
        </div>
      )}
    </>
  )
}

interface DifferenceProps {
  photo: string
  index: number
  difference: DifferenceFact
  error: number
}

/** A place where figure and photo differ. As soon as it is chosen, it says what helps. */
function Difference({ photo, index, difference, error }: DifferenceProps) {
  const { chosen, open, lookAt, paint } = useBench()
  const t = useTexts()
  const { is_sure, kind, at } = difference
  const isChosen = !!chosen && "photo" in chosen && chosen.photo === photo && chosen.difference === index
  const isMissing = kind === "missing"
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (isChosen) box.current?.scrollIntoView({ block: "nearest" })
  }, [isChosen])
  return (
    <div ref={box} className={cn("rounded-md", isChosen && "bg-accent")}>
      <Row
        tone={is_sure ? "problem" : "guess"}
        title={differenceWords(difference, t).title}
        more={is_sure ? t.photo.measured(t.mm(error)) : t.photo.guess}
        chosen={isChosen}
        onClick={() => open({ photo, difference: index })}
      />
      {isChosen && (
        <p className="pr-2 pb-1.5 pl-8.5 text-xs text-pretty">
          {!is_sure ? t.photo.checkLine : isMissing ? t.photo.onlyOtherModel : t.photo.removeIt}
          <Links>
            <Link onClick={() => (isMissing ? lookAt(at) : open({ place: at }))}>{t.photo.showOnFigure}</Link>
            <Link onClick={() => paint(photo)}>{t.files.correct}</Link>
          </Links>
        </p>
      )}
    </div>
  )
}
