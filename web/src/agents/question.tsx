import { XIcon } from "lucide-react"
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react"

import { addressOf, go } from "@/address"
import { photoAnswer, printAnswer, printWords } from "@/answers"
import { answer } from "@/api"
import { Guess } from "@/colours/from-photo"
import { isColoured, listWords } from "@/colours/words"
import { Button } from "@/components/ui/button"
import { Terms } from "@/drafts/terms"
import type { HistoryEntry } from "@/engine"
import { kindsFor } from "@/export/out"
import { allWords, whoIs } from "@/history/words"
import { useLasting } from "@/parts/lasting"
import { Sign, type Tone } from "@/parts/sign"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"
import { useAsked, type Question as Asked } from "./asked"

/** So long nobody can press the buttons: a click that was meant for something else a moment ago must not answer. */
const TOO_EARLY_MS = 700

/** The question of an agent, as a strip between the figure and the answers. */
export function Question() {
  const { facts } = useBench()
  const t = useTexts()
  const asked = useAsked(facts.project)
  const last = useRef<Asked>(undefined)
  const answered = useRef<string>(undefined)
  /** Whose question went away without an answer from here, and what the last change was when it came up. */
  const [over, setOver] = useState<{ who: string; since: string | undefined } | null>(null)
  const change = facts.history.findLast(({ undone }) => !undone)
  const since = useRef<string>(undefined)

  useEffect(() => {
    const { by, work } = last.current ?? {}
    setOver(!asked && by && work !== answered.current ? { who: whoIs(by, t), since: since.current } : null)
    last.current = asked
    since.current = change?.id
  }, [asked?.work])

  if (asked) {
    const say = async (yes: boolean) => {
      answered.current = asked.work
      try {
        await answer(asked.work, yes)
        if (yes && isDeletion(asked.asks)) go(addressOf(), true)
      } catch {
        // It was over already, and the click came too late.
        answered.current = undefined
        setOver({ who: whoIs(asked.by, t), since: since.current })
      }
    }
    return <Strip key={asked.work} {...asked} onAnswer={say} />
  }
  if (!over) return null
  const isMine = change?.by.kind === "person" && change.id !== over.since
  return (
    <div role="status" className="flex shrink-0 items-start gap-2 border-t py-3 pr-3 pl-5">
      <p className="flex-1 self-center text-pretty">
        {isMine ? t.agents.overByYou(over.who) : t.agents.over(over.who)}
      </p>
      <Button variant="ghost" size="icon-sm" aria-label={t.common.close} onClick={() => setOver(null)}>
        <XIcon />
      </Button>
    </div>
  )
}

function Strip({ by, asks, onAnswer }: Asked & { onAnswer: (yes: boolean) => Promise<void> }) {
  const t = useTexts()
  const isReady = useLasting(true, TOO_EARLY_MS)
  const [isAnswered, setAnswered] = useState(false)
  const who = whoIs(by, t)
  const [isDelete, isLoad] = [isDeletion(asks), asks.load_bytes !== null]
  const title = isLoad
    ? (asks.with_licence ? t.agents.asksLoad : t.agents.asksColours)(who)
    : (isDelete ? t.agents.asksDelete : t.agents.asksExport)(who, asks.name)
  const say = async (yes: boolean) => {
    setAnswered(true)
    await onAnswer(yes)
    setAnswered(false)
  }
  const isOff = !isReady || isAnswered
  return (
    <section
      aria-label={title}
      className="@container max-h-[45%] shrink-0 overflow-y-auto border-t-2 border-primary px-5 py-4"
    >
      <div className="grid gap-x-8 gap-y-4 @xl:grid-cols-2">
        <div className="space-y-3">
          <div className="space-y-1">
            <div role="alert">
              <h2 className="font-medium text-pretty">{title}</h2>
            </div>
            {isDelete && <p className="text-pretty text-muted-foreground">{t.start.deleteWhat}</p>}
            {isLoad && <Terms bytes={asks.load_bytes!} hasLicence={asks.with_licence} />}
            {!isDelete && !isLoad && <What {...asks} />}
          </div>
          <OnlyClicks>
            {isDelete ? (
              <Button className={RED} disabled={isOff} onClick={() => say(true)}>
                {t.start.deleteYes}
              </Button>
            ) : (
              <Button disabled={isOff} onClick={() => say(true)}>
                {isLoad
                  ? asks.with_licence
                    ? t.drafts.load
                    : t.drafts.loadColours
                  : asks.passed
                    ? t.common.next.export
                    : t.common.next.exportAnyway}
              </Button>
            )}
            <Button variant="outline" disabled={isOff} onClick={() => say(false)}>
              {isDelete ? t.start.deleteNo : t.agents.no}
            </Button>
          </OnlyClicks>
        </div>
        {!isDelete && !isLoad && <Changes agent={who} changes={asks.changes} />}
      </div>
    </section>
  )
}

/** The engine names nothing else that would go for good. */
const isDeletion = ({ folder, load_bytes }: Asked["asks"]) => folder === null && load_bytes === null

/** The red of `variant="destructive"` is a pale one, and this is the one button in the app that takes everything. */
const RED = "bg-destructive text-white hover:bg-destructive/85 dark:text-background"

/** Both answers about the figure, what an export would write, and where. */
function What({ passed, folder, open_in_slicer }: Asked["asks"]) {
  const { facts } = useBench()
  const t = useTexts()
  const { agents } = t
  const isUsual = folder!.endsWith(`/${facts.project}/export`)
  const first = kindsFor(facts)[0].toUpperCase()
  const print = printAnswer(facts, false, t)
  const photo = photoAnswer(facts, false, t)
  return (
    <>
      <Told question={t.repair.question} tone={print.tone}>
        {printWords(facts, t)}
        {!passed && ` ${t.exporting.marked}`}
      </Told>
      <Told question={t.photo.question} tone={photo.tone}>
        {photo.words}.
      </Told>
      {facts.colours && isColoured(facts.colours) && (
        <p className="text-pretty">
          <span className="text-muted-foreground">{t.colours.row}:</span> {listWords(facts.colours, t)}
        </p>
      )}
      {facts.colours?.from_photo && <Guess {...facts.colours.from_photo} />}
      <p className="text-pretty wrap-anywhere text-muted-foreground">
        {isUsual ? agents.filesGoHere(first) : agents.filesGoTo(first, folder!)} {!isUsual && <br />}
        {open_in_slicer && agents.slicerOpens}
      </p>
    </>
  )
}

function Told({ question, tone, children }: { question: string; tone: Tone; children: ReactNode }) {
  return (
    <p className="flex gap-2">
      <Sign tone={tone} />
      <span className="text-pretty">
        <span className="text-muted-foreground">{question}</span> {children}
      </span>
    </p>
  )
}

/**
 * Buttons that no key presses. A question comes up while somebody works, and what they type at that moment must not become
 * an answer. The key only says so. A screen reader presses the buttons without a key.
 */
function OnlyClicks({ children }: { children: ReactNode }) {
  const { agents } = useTexts()
  const [isHinted, setHinted] = useState(false)
  const block = (event: KeyboardEvent) => {
    if (event.key !== "Enter" && event.key !== " ") return
    event.preventDefault()
    setHinted(true)
  }
  return (
    <div className="flex items-center gap-2" onKeyDownCapture={block} onKeyUpCapture={block}>
      {children}
      {/* Beside the buttons, or they would move. */}
      <p role="status" className="min-w-0 pl-1 text-2xs leading-tight text-pretty text-muted-foreground">
        {isHinted && agents.onlyClick}
      </p>
    </div>
  )
}

/** Every change that the person hasn't made themselves nor exported yet, so that nothing goes out unseen. */
function Changes({ agent, changes }: { agent: string; changes: HistoryEntry[] }) {
  const { facts, showChange } = useBench()
  const t = useTexts()
  return (
    <div className="max-w-md min-w-0">
      <h3 className="font-medium">{t.agents.changes}</h3>
      {changes.length === 0 && <p className="mt-1 text-muted-foreground">{t.agents.noChanges}</p>}
      <ul className="mt-1">
        {changes.map((change) => {
          const words = allWords(change, t, facts)
          const who = whoIs(change.by, t)
          return (
            <li key={change.id} className="flex items-baseline gap-2">
              <span className="min-w-0 flex-1 wrap-anywhere first-letter:uppercase">
                {who === agent ? words : t.agents.doing(who, words)}
              </span>
              <Button variant="ghost" size="sm" onClick={() => showChange(change)}>
                {t.common.show}
              </Button>
            </li>
          )
        })}
      </ul>
    </div>
  )
}
