import { cn } from "cn"
import { BotIcon, HistoryIcon, Redo2Icon, Undo2Icon, UserIcon } from "lucide-react"
import { useState } from "react"

import { Button } from "@/components/ui/button"
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from "@/components/ui/popover"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"
import { allWords, linesOf, wayTo, whoIs, type Line } from "./words"

/** The button "History" in the top bar and the list behind it: who changed what, and the way back to there. */
export function History() {
  const { facts } = useBench()
  const { history } = useTexts()
  const [isOpen, setOpen] = useState(false)
  const lines = linesOf(facts.history)
  const isWhole = !!lines.at(-1)?.entry.changed.started
  return (
    <Popover open={isOpen} onOpenChange={setOpen}>
      <PopoverTrigger render={<Button variant="ghost" />}>
        <HistoryIcon /> <span className="narrow:sr-only">{history.title}</span>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        className="max-h-[min(36rem,calc(100dvh-4rem))] w-88 max-w-[calc(100vw-1rem)] gap-0 overflow-y-auto p-1.5"
      >
        <PopoverTitle className="sr-only">{history.title}</PopoverTitle>
        <ol>
          {lines.map((line) => (
            <Row key={line.entry.id} {...line} onDone={() => setOpen(false)} />
          ))}
        </ol>
        {!isWhole && <p className="px-2.5 py-2 text-xs text-muted-foreground">{history.older}</p>}
      </PopoverContent>
    </Popover>
  )
}

function Row({ entry, steps, onDone }: Line & { onDone: () => void }) {
  const { facts } = useBench()
  const t = useTexts()
  const { by, time, has_model } = entry
  const Icon = by.kind === "agent" ? BotIcon : UserIcon
  const isUndone = steps > 0
  return (
    <li
      aria-current={steps === 0 || undefined}
      className={cn("flex gap-2.5 rounded-md px-2.5 py-2", steps === 0 && "bg-accent")}
    >
      <Icon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
      <div className="min-w-0 flex-1">
        <p className={cn("wrap-anywhere first-letter:uppercase", isUndone && "text-muted-foreground line-through")}>
          {allWords(entry, t, facts)}
        </p>
        <p className="text-xs text-muted-foreground">
          {[whoIs(by, t), t.when(time), ...(isUndone ? [t.history.undone] : [])].join(" · ")}
        </p>
      </div>
      {steps === 0 && <span className="self-center px-1.5 text-xs font-medium">{t.history.now}</span>}
      {/* Before the first 3D model there is nothing to look at. */}
      {steps !== 0 && has_model && <Return entry={entry} steps={steps} onDone={onDone} />}
    </li>
  )
}

/** Makes everything as it was after a change. */
function Return({ onDone, ...line }: Line & { onDone: () => void }) {
  const { facts, change, working } = useBench()
  const t = useTexts()
  const { goBack, goBackTo, bringBack, bringBackTo } = t.history
  const words = allWords(line.entry, t)
  const isUndone = line.steps > 0
  const go = () => {
    onDone()
    void change("undo", wayTo(line, facts.history))
  }
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="icon-sm"
            className="self-center"
            aria-label={(isUndone ? bringBackTo : goBackTo)(words)}
            disabled={!!working}
            onClick={go}
          >
            {isUndone ? <Redo2Icon /> : <Undo2Icon />}
          </Button>
        }
      />
      <TooltipContent side="left">{isUndone ? bringBack : goBack}</TooltipContent>
    </Tooltip>
  )
}
