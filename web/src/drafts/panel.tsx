import { PenLineIcon, PlusIcon } from "lucide-react"
import { useId, useRef, useState, type ReactNode } from "react"

import { takesWords } from "@/colours/words"
import { Button } from "@/components/ui/button"
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Switch } from "@/components/ui/switch"
import { changeWords, linesOf, wayTo } from "@/history/words"
import { useLive } from "@/live"
import { modelInUse } from "@/next"
import { firstPhoto, hasCutOut } from "@/photo/match"
import { useBench, type Working } from "@/project/bench"
import { Foot, HowFar, Troubles } from "@/project/foot"
import { Ways } from "@/project/next-button"
import { useTexts } from "@/texts"
import { doingWords } from "./drafts"
import { Terms } from "./terms"

/** Instead of the steps: the way from a photo to a 3D model, one question at a time. */
export function ModelPanel() {
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4">
      <Question />
    </div>
  )
}

function Question() {
  const { facts, isUpToDate, working, stop, drafts } = useBench()
  const { now } = useLive()
  // It stays until the project has its new 3D model. Else the choice from before would flash up.
  const finishing = useRef<Working | null>(null)
  if (working?.progress) finishing.current = working
  else if (!working && isUpToDate) finishing.current = null
  const making = finishing.current ?? drafts.drafting
  if (making) {
    return (
      <div className="space-y-5">
        <Making {...making} onStop={finishing.current ? stop : drafts.stop} />
        {!finishing.current && drafts.all.length > 0 ? <Choice /> : <Troubles />}
      </div>
    )
  }
  if (!now?.ai_model.is_possible) return <OnlyModels />
  if (facts.photos.length === 0) return <NoPhoto />
  return drafts.all.length > 0 && !drafts.isAtPhoto ? <Choice /> : <Outline />
}

/** What the AI model is busy with, how far it is, and how to stop it. */
function Making({ doing, progress, onStop }: Pick<Working, "doing" | "progress"> & { onStop: () => void }) {
  const t = useTexts()
  return (
    <section className="space-y-4">
      <div className="space-y-2">
        <Title isLive>{doingWords(doing, progress, t)}</Title>
        {doing === "waiting" && <p className="text-pretty">{t.drafts.waits}</p>}
      </div>
      <HowFar doing={doing} progress={progress} />
      <Button variant="outline" onClick={onStop}>
        {t.common.work.stop}
      </Button>
    </section>
  )
}

/** The photo with its outline. That is worth a look before minutes of work. */
function Outline() {
  const { facts, scene, paint, working, chooseFiles, chooseModel, drafts } = useBench()
  const { now } = useLive()
  const t = useTexts()
  const { photos } = facts
  const { to_load_bytes: bytes, draft_seconds: seconds } = now!.ai_model
  const seen = scene?.view === "photo" ? scene : null
  const shown = photos.find(({ id }) => id === seen?.photo.id) ?? firstPhoto(photos)!
  const { id, cut_out } = shown
  const ownModel = { button: t.drafts.ownModel, onClick: chooseModel }
  const hasOutline = hasCutOut(shown)
  const lack = seen?.photo.id === id ? seen.lack : null
  const how = { cut_off: t.drafts.cutOff, small: t.drafts.isSmall }
  const subjects = "subjects" in cut_out ? cut_out.subjects.length : 0
  const change = (
    <div className="flex flex-wrap gap-2">
      {hasOutline && (
        <Button variant="outline" disabled={!!working} onClick={() => paint(id)}>
          <PenLineIcon /> {t.files.correct}
        </Button>
      )}
      <Button variant="outline" disabled={!!working} onClick={chooseFiles}>
        <PlusIcon /> {t.common.next.addPhoto}
      </Button>
    </div>
  )
  return (
    <section className="space-y-4">
      <div className="space-y-2">
        <Title>{hasOutline ? t.drafts.outline : t.photo.cutOutTitle}</Title>
        <p className="text-pretty">{!hasOutline ? t.common.next.giveCutOutWhy : lack ? how[lack] : t.drafts.outlineHow}
        </p>
        {subjects > 1 && <p>{t.files.subjects(subjects)}</p>}
        {photos.length > 1 && <p className="text-xs text-pretty text-muted-foreground">{t.drafts.whichPhoto}</p>}
      </div>
      {change}
      <Foot className="border-0 px-0 pt-2 pb-0">
        {hasOutline ? (
          <>
            {bytes > 0 && <Terms bytes={bytes} />}
            <Ways
              why={[t.drafts.whatYouGet, seconds && t.drafts.takes(t.minutes(3 * seconds))].filter(Boolean).join(" ")}
              button={bytes > 0 ? t.drafts.load : t.drafts.make}
              onClick={() => drafts.make(id)}
              other={ownModel}
            />
          </>
        ) : (
          <Ways button={t.common.next.giveCutOut} onClick={() => paint(id)} other={ownModel} />
        )}
        {drafts.all.length > 0 && <Quiet onClick={() => drafts.goToPhoto(false)}>{t.drafts.toDrafts}</Quiet>}
        <WayBack />
      </Foot>
    </section>
  )
}

/** The drafts are in the room beside it. One of them becomes the figure. */
function Choice() {
  const { facts, drafts, change, forgive, goTo } = useBench()
  const { now } = useLive()
  const t = useTexts()
  const { all, chosen, drafting, make, goToPhoto } = drafts
  const { to_load_bytes: bytes, finish_seconds: seconds } = now!.ai_model
  const draft = all.find(({ number }) => number === chosen)
  const model = draft?.model
  const isInUse = !!model && model === modelInUse(facts)?.id
  // As the person had it last time.
  const [hasColours, setColours] = useState(now!.ai_model.with_colours)
  const why = [
    // One that was finished before is there at once.
    chosen && !model && seconds && t.drafts.takes(t.minutes(seconds)),
    chosen && drafting && t.drafts.stopsRest,
  ]
  const finish = () => {
    if (isInUse) goTo("repair")
    else void change("finish_draft", { draft: draft!.id, colours: hasColours })
  }
  return (
    <section className="space-y-4">
      <div className="space-y-2">
        {!drafting && <Title>{t.drafts.choose}</Title>}
        <p className="text-pretty">{t.drafts.chooseHow}</p>
      </div>
      <Foot className="border-0 px-0 pt-2 pb-0">
        {bytes > 0 && <Terms bytes={bytes} />}
        {/* A figure that is there gets its colours in step 4. */}
        {!isInUse && <WithColours isOn={hasColours} onTurn={setColours} />}
        <Ways
          why={why.filter(Boolean).join(" ")}
          button={chosen ? t.drafts.finish(chosen) : t.drafts.finishNone}
          isOff={!chosen}
          onClick={finish}
          other={drafting ? undefined : { button: t.drafts.more, onClick: () => make(all[0].photo, true), isOutlined: true }}
        />
        {!drafting && (
          <Quiet
            onClick={() => {
              forgive()
              goToPhoto(true)
            }}
          >
            {t.drafts.toPhoto}
          </Quiet>
        )}
        <WayBack />
      </Foot>
    </section>
  )
}

/** Whether the figure gets the colours of the photo right away. It says how long that takes, before anybody has to wait. */
function WithColours({ isOn, onTurn }: { isOn: boolean; onTurn: (isOn: boolean) => void }) {
  const { now } = useLive()
  const t = useTexts()
  const id = useId()
  return (
    <Field orientation="horizontal" className="pb-1">
      <FieldContent>
        <FieldLabel htmlFor={id}>{t.colours.fromPhoto.withColours}</FieldLabel>
        <FieldDescription className="text-xs">
          {takesWords(now!.ai_model, t, true)} {t.colours.fromPhoto.later}
        </FieldDescription>
      </FieldContent>
      <Switch id={id} checked={isOn} onCheckedChange={onTurn} />
    </Field>
  )
}

/** Neither a photo nor a 3D model. */
function NoPhoto() {
  const { chooseFiles, chooseModel } = useBench()
  const { drafts } = useTexts()
  return (
    <section className="space-y-4">
      <div className="space-y-2">
        <Title>{drafts.nothing}</Title>
        <p className="text-pretty">{drafts.nothingHow}</p>
      </div>
      <Foot className="border-0 p-0">
        <Ways
          button={drafts.choosePhotos}
          onClick={chooseFiles}
          other={{ button: drafts.ownModel, onClick: chooseModel }}
        />
        <WayBack />
      </Foot>
    </section>
  )
}

/** Miniaturist runs on a computer that can't make 3D models. */
function OnlyModels() {
  const { chooseModel } = useBench()
  const t = useTexts()
  return (
    <section className="space-y-4">
      <div className="space-y-2">
        <Title>{t.drafts.missing}</Title>
        <p className="text-pretty">{t.failures.not_this_computer}</p>
      </div>
      <Foot className="border-0 p-0">
        <Ways button={t.drafts.chooseModel} onClick={chooseModel} />
        <WayBack />
      </Foot>
    </section>
  )
}

/** Back to the figure that is there, or to the 3D model that an agent or the command line has taken back. */
function WayBack() {
  const { facts, change, forgive, goTo, working } = useBench()
  const t = useTexts()
  if (modelInUse(facts)) {
    const leave = () => {
      forgive()
      goTo("repair")
    }
    return <Quiet onClick={leave}>{t.drafts.keep}</Quiet>
  }
  const lines = linesOf(facts.history).filter(({ entry }) => entry.has_model)
  const line = lines.findLast(({ steps }) => steps > 0) ?? lines[0]
  if (!line) return null
  const words = changeWords(line.entry, t)
  return (
    <>
      <p className="pt-2 text-xs text-muted-foreground">{t.drafts.tookBack}</p>
      <Quiet isOff={!!working} onClick={() => change("undo", wayTo(line, facts.history))}>
        {line.steps > 0 ? t.history.redoThis(words) : t.history.goBackTo(words)}
      </Quiet>
    </>
  )
}

function Title({ isLive, children }: { isLive?: boolean; children: string }) {
  return (
    <h2 className="text-xl font-medium text-balance" aria-live={isLive ? "polite" : undefined}>
      {children}
    </h2>
  )
}

function Quiet({ isOff, onClick, children }: { isOff?: boolean; onClick: () => unknown; children: ReactNode }) {
  return (
    <Button variant="ghost" className="w-full" disabled={isOff} onClick={onClick}>
      <span className="truncate">{children}</span>
    </Button>
  )
}
