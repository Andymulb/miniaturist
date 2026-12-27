import { cn } from "cn"
import { BotIcon, XIcon } from "lucide-react"
import { useState } from "react"

import { Button } from "@/components/ui/button"
import { FilesGone, InFinder, useLastFiles } from "@/export/last-export"
import { around, changeWords, whoIs } from "@/history/words"
import { useLive } from "@/live"
import { modelInUse } from "@/next"
import { useBench } from "@/project/bench"
import { PANE } from "@/project/pane"
import { useTexts } from "@/texts"
import { useAsked } from "./asked"
import { newsOf, seenSoFar } from "./changes"

/** What an agent has just done with the figure, until the person closes it or does something themselves. */
export function News() {
  const { facts, working, change, showChange } = useBench()
  const t = useTexts()
  const { isRemote } = useLive()
  const [seen, setSeen] = useState(() => seenSoFar(facts))
  const files = useLastFiles()
  const isAsked = !!useAsked(facts.project)
  const news = newsOf(facts, seen)
  // The question lists all changes itself.
  if (!news || working || isAsked) return null
  const close = () => setSeen(seenSoFar(facts))
  const isChange = "changed" in news
  const hasModel = !!modelInUse(facts)
  // The 3D model of that export was taken back.
  if (!isChange && !hasModel) return null
  const canUndo = isChange && around(facts.history).undo?.id === news.id
  return (
    <div
      role="status"
      className={cn(
        PANE,
        "flex max-w-full items-center gap-x-1 py-1 pr-1 pl-3 text-xs *:shrink-0",
        !isChange && "flex-wrap",
      )}
    >
      <BotIcon aria-hidden className="mr-1 size-4 shrink-0 text-muted-foreground" />
      <span className="mr-2 min-w-0 shrink! truncate">
        {t.agents.doing(whoIs(news.by, t), isChange ? changeWords(news, t) : t.agents.exported)}
      </span>
      {isChange ? (
        <>
          {/* Without a 3D model there is no figure to show it on. */}
          {hasModel && (
            <Button variant="outline" size="sm" onClick={() => showChange(news)}>
              {t.common.show}
            </Button>
          )}
          {canUndo && (
            <Button
              variant="ghost"
              size="sm"
              onClick={() => {
                close()
                void change("undo", { change: news.id })
              }}
            >
              {t.history.undo}
            </Button>
          )}
        </>
      ) : (
        !isRemote && (
          <>
            <InFinder size="sm" onClick={files.show} />
            {files.isGone && <FilesGone />}
          </>
        )
      )}
      <Button variant="ghost" size="icon-sm" aria-label={t.common.close} onClick={close}>
        <XIcon />
      </Button>
    </div>
  )
}
