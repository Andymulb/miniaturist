import { cn } from "cn"
import { Redo2Icon, Undo2Icon } from "lucide-react"
import { useEffect } from "react"

import { AtWork } from "@/agents/at-work"
import { Button } from "@/components/ui/button"
import { ButtonGroup } from "@/components/ui/button-group"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import type { HistoryEntry } from "@/engine"
import { History } from "@/history/history"
import { around, changeWords, whoIs } from "@/history/words"
import { Menu } from "@/menu"
import { useTexts } from "@/texts"
import { useBench } from "./bench"

/** The top bar of a project: its name, undo and redo, the history and the menu. */
export function Bar() {
  const { facts, change, painting, isAtModel } = useBench()
  const t = useTexts()
  // Nobody should undo something that they don't see.
  const { undo, redo } = isAtModel ? {} : around(facts.history)
  const words = (entry: HistoryEntry) => changeWords(entry, t)
  const undoIt = () => undo && change("undo", { change: undo.id })
  const redoIt = () => redo && change("undo", { change: redo.id, redo: true })

  useEffect(() => {
    // While somebody paints, the brush has an undo of its own.
    if (painting) return
    const press = (event: KeyboardEvent) => {
      const isTyping =
        event.target instanceof Element && event.target.closest("input:not([type=range]), textarea, [role=dialog]")
      if (event.key.toLowerCase() !== "z" || !(event.metaKey || event.ctrlKey) || isTyping) return
      event.preventDefault()
      void (event.shiftKey ? redoIt() : undoIt())
    }
    window.addEventListener("keydown", press)
    return () => window.removeEventListener("keydown", press)
  })

  return (
    <>
      <span aria-hidden className="text-muted-foreground narrow:hidden">
        /
      </span>
      <h1 className="min-w-0 truncate text-sm">{facts.name}</h1>
      <span className="ml-auto" />
      <AtWork project={facts.project} />
      {(undo || redo) && (
        <ButtonGroup className={cn(painting && "invisible")}>
          <Named tip={undo && t.history.undoThis(t.history.by(words(undo), whoIs(undo.by, t)))}>
            <Button
              variant="outline"
              onClick={undoIt}
              disabled={!undo}
              aria-label={undo && t.history.undoThis(words(undo))}
            >
              <Undo2Icon />
              <span className="max-w-72 truncate narrow:hidden">
                {t.history.undo}
                {undo && <span className="hidden font-normal text-muted-foreground xl:inline">: {words(undo)}</span>}
              </span>
            </Button>
          </Named>
          <Named tip={redo && t.history.redoThis(t.history.by(words(redo), whoIs(redo.by, t)))}>
            <Button
              variant="outline"
              size="icon"
              onClick={redoIt}
              disabled={!redo}
              aria-label={redo ? t.history.redoThis(words(redo)) : t.history.redo}
            >
              <Redo2Icon />
            </Button>
          </Named>
        </ButtonGroup>
      )}
      {!painting && !isAtModel && <History />}
      <Menu />
    </>
  )
}

/** Says in a tooltip what exactly a button would take back. */
function Named({ tip, children }: { tip: string | undefined; children: React.ReactElement }) {
  return (
    <Tooltip>
      <TooltipTrigger render={children} />
      {tip && <TooltipContent>{tip}</TooltipContent>}
    </Tooltip>
  )
}
