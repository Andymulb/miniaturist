import { cn } from "cn"
import { useEffect, useMemo, useState } from "react"

import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group"
import { Spinner } from "@/components/ui/spinner"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import type { DraftFact } from "@/engine"
import { modelInUse } from "@/next"
import { usePicture } from "@/pictures"
import { useBench, type Bench } from "@/project/bench"
import { loadDraft } from "@/project/scene"
import { Sign } from "@/parts/sign"
import { StageView, type Mesh, type Stage } from "@/stage"
import { useTexts } from "@/texts"
import { newestPage, pagesOf, type Tile } from "./drafts"
import { Together } from "./together"

/** What the room of the drafts shows now. Nothing while there is only the photo. */
export function useTiles({ drafts }: Bench): Tile[][] {
  const { all, drafting, isAtPhoto } = drafts
  const progress = drafting?.doing === "drafting" ? drafting.progress : null
  return useMemo(() => (isAtPhoto ? [] : pagesOf(all, progress)), [all, progress, isAtPhoto])
}

/** The photo with three drafts beside it, which turn together. It lies over the figure's room. */
export function DraftsRoom({ pages }: { pages: Tile[][] }) {
  const { drafts, facts } = useBench()
  const t = useTexts()
  // The newest ones, until somebody wants to see others.
  const [wanted, setWanted] = useState<number | null>(null)
  useEffect(() => setWanted(null), [pages.length])
  const [together] = useState(() => new Together())
  const { photo, chosen, choose, drafting } = drafts
  const page = Math.min(wanted ?? newestPage(pages, drafting?.progress ?? null), pages.length - 1)
  const now = drafting?.progress?.draft
  return (
    <div className="absolute inset-0 flex flex-col gap-3 bg-background p-3">
      {pages.length > 1 && (
        <ToggleGroup
          aria-label={t.drafts.rounds}
          className="mx-auto shrink-0 rounded-lg p-0.5 ring-1 ring-border"
          spacing={0.5}
          size="sm"
          value={[String(page)]}
          onValueChange={([page]) => page && setWanted(Number(page))}
        >
          {pages.map((tiles, i) => (
            <ToggleGroupItem key={i} value={String(i)} className="px-3 aria-pressed:bg-accent">
              {t.drafts.round(tiles[0].number, tiles.at(-1)!.number)}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
      )}
      <RadioGroup
        aria-label={t.drafts.choose}
        className="min-h-0 flex-1 grid-cols-2 grid-rows-2 gap-3"
        value={chosen}
        onValueChange={(number) => choose(number as number)}
      >
        {photo && <Photo key={photo} photo={photo} />}
        {pages[page].map(({ number, draft }) =>
          draft ? (
            <Draft
              key={draft.id}
              draft={draft}
              together={together}
              inUse={!!draft.model && draft.model === modelInUse(facts)?.id}
            />
          ) : (
            <div key={number} className={TILE}>
              <div className="grid min-h-0 flex-1 place-items-center bg-stage">
                {number === now && <Spinner className="size-6 text-primary" />}
              </div>
              <p className={CAPTION}>
                {t.drafts.draft(number)}
                <span className="text-xs font-normal text-muted-foreground">
                  {number === now ? t.drafts.isMade : t.drafts.isNext}
                </span>
              </p>
            </div>
          ),
        )}
      </RadioGroup>
    </div>
  )
}

const TILE = "relative flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border"
const CAPTION = "flex h-10 shrink-0 items-center gap-2.5 border-t bg-background px-3 font-medium"

function Photo({ photo }: { photo: string }) {
  const { facts } = useBench()
  const { common } = useTexts()
  const picture = usePicture(`${facts.project}/photos/${photo}`)
  return (
    <div className={TILE}>
      <div className="relative min-h-0 flex-1 bg-stage">
        {picture && <img src={picture} alt="" className="absolute inset-0 size-full object-contain" />}
      </div>
      <p className={CAPTION}>{common.view.photo}</p>
    </div>
  )
}

interface DraftProps {
  draft: DraftFact
  together: Together
  inUse: boolean
}

function Draft({ draft, together, inUse }: DraftProps) {
  const { facts, drafts, fail, working } = useBench()
  const { drafts: words, common } = useTexts()
  const [mesh, setMesh] = useState<Mesh | null>(null)
  const [stage, setStage] = useState<Stage | null>(null)
  const name = words.draft(draft.number)
  // Over a network, the shape takes a while. Its picture is there at once.
  const picture = usePicture(`${facts.project}/drafts/${draft.id}/picture`)
  useEffect(() => {
    let isOver = false
    loadDraft(facts.project, draft.id).then(
      (mesh) => isOver || setMesh(mesh),
      (error: unknown) => isOver || fail(error),
    )
    return () => void (isOver = true)
  }, [facts.project, draft.id, fail])
  // After `StageView` has shown it.
  useEffect(() => (stage && mesh ? together.join(stage) : undefined), [together, stage, mesh])
  return (
    <div className={`${TILE} has-data-checked:border-primary has-data-checked:ring-2 has-data-checked:ring-primary`}>
      {/* On the picture, the arrow keys turn all drafts. Only on the radio button, they choose another one. */}
      <div
        className="relative min-h-0 flex-1"
        onKeyDown={(event) => event.key.startsWith("Arrow") && event.stopPropagation()}
      >
        <StageView
          label={name}
          mesh={mesh}
          raw
          onReady={setStage}
          onPick={working ? undefined : () => drafts.choose(draft.number)}
          className="[&>canvas]:cursor-grab!"
        />
        {!mesh && (
          <div className="absolute inset-0 grid animate-in place-items-center delay-300 fill-mode-both fade-in">
            {picture && (
              <div className="absolute inset-0 bg-picture">
                {/* The engine draws it on this light grey. So the ground of the page shines through everywhere. */}
                <div className="size-full bg-[#f0f0f0] mix-blend-multiply">
                  <img src={picture} alt="" className="size-full object-contain" />
                </div>
              </div>
            )}
            <Spinner aria-label={common.view.loading} className="relative size-6 text-primary" />
          </div>
        )}
      </div>
      <label className={CAPTION}>
        <RadioGroupItem value={draft.number} disabled={!!working} />
        {name}
        {inUse && (
          // On a phone there is no room for it beside the name.
          <span className="text-xs font-normal text-muted-foreground narrow:absolute narrow:top-2 narrow:left-2 narrow:rounded-md narrow:bg-background narrow:px-2 narrow:py-0.5">
            {words.inUse}
          </span>
        )}
        {draft.loose_percent && (
          // The figure can be turned under it.
          <span
            className={cn(
              "pointer-events-none absolute top-2 left-2 flex max-w-[calc(100%-1rem)] gap-1.5 rounded-md bg-background px-2 py-0.5 text-xs font-normal",
              inUse && "narrow:top-8",
            )}
          >
            <Sign tone="warning" className="mt-px size-3.5" />
            {words.isLoose}
          </span>
        )}
      </label>
    </div>
  )
}
