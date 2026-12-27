import { cn } from "cn"
import { useEffect, useRef, type FocusEvent, type ReactNode } from "react"

import { Button } from "@/components/ui/button"
import { Progress } from "@/components/ui/progress"
import { Spinner } from "@/components/ui/spinner"
import { doingWords, howFar } from "@/drafts/drafts"
import { failureWords } from "@/failures"
import { isBad } from "@/intake"
import { useLasting } from "@/parts/lasting"
import { BadFiles, Trouble } from "@/parts/trouble"
import { useTexts } from "@/texts"
import { useBench, type Working } from "./bench"
import { NextButton } from "./next-button"

/** The upper part of an open step. Only this part scrolls. */
export function StepBody({ className, children }: { className?: string; children: ReactNode }) {
  return <div className={cn("more-below min-h-0 flex-1 overflow-y-auto px-4 pt-2 pb-4", className)}>{children}</div>
}

/**
 * The lower part of an open step: what went wrong, and the filled button. While something goes on, it says what and offers
 * to stop it instead. Without children, the button is the one that `whatNext` finds. `help` stands below what went wrong, for
 * a button that puts it right.
 */
export function Foot({ help, className, children }: { help?: ReactNode; className?: string; children?: ReactNode }) {
  const { working, scene, stop } = useBench()
  const isLong = useLasting(!!working)
  return (
    <div
      {...useKeptFocus()}
      className={cn("shrink-0 space-y-2 border-t bg-background p-4 tight:py-2 outline-none", className)}
    >
      <Troubles help={help} />
      {working && (isLong || !scene) ? <InProgress {...working} onStop={stop} /> : (children ?? <NextButton />)}
    </div>
  )
}

/** What went wrong with files or with the last change, until somebody closes it. */
export function Troubles({ help }: { help?: ReactNode }) {
  const { refused, files, forgive } = useBench()
  const t = useTexts()
  return (
    <>
      {files.some(isBad) && (
        <Trouble onClose={forgive}>
          <BadFiles files={files} />
        </Trouble>
      )}
      {refused && (
        <Trouble onClose={forgive}>
          {failureWords(refused, t)}
          {help}
        </Trouble>
      )}
    </>
  )
}

/** Whoever has pressed a button with the keyboard goes on from here, although that button makes room for something else. */
export function useKeptFocus() {
  const ref = useRef<HTMLDivElement>(null)
  const isHere = useRef(false)
  useEffect(() => {
    if (isHere.current && document.activeElement === document.body) ref.current?.focus({ preventScroll: true })
  })
  return {
    ref,
    tabIndex: -1,
    onFocus: () => void (isHere.current = true),
    // A button that goes away or can't be pressed any more isn't left by the person.
    onBlur: ({ target }: FocusEvent) => void (isHere.current = !target.isConnected || target.matches(":disabled")),
  }
}

/** A bar for work that takes minutes, and how long the rest takes. */
export function HowFar({ doing, progress }: Pick<Working, "doing" | "progress">) {
  const t = useTexts()
  if (!progress) return null
  return (
    <div className="w-full space-y-2">
      <Progress value={Math.floor((100 * progress.done) / progress.of)} aria-label={doingWords(doing, progress, t)} />
      <p className="text-xs text-pretty text-muted-foreground">{howFar(doing, progress, t)}</p>
    </div>
  )
}

/** What goes on, for whom, how far it is, and how to stop it. */
export function InProgress({ doing, progress, agent, isNext, onStop }: Working & { onStop: () => void }) {
  const t = useTexts()
  const { common, agents } = t
  return (
    <div className="flex min-h-10 flex-wrap items-center gap-3">
      <Spinner className="size-5 shrink-0 text-primary" />
      <div className="min-w-0 flex-1" aria-live="polite">
        <p className="font-medium text-balance">{doingWords(doing, progress, t)}</p>
        {agent && (
          <p className="text-xs text-pretty text-muted-foreground">
            {(isNext ? agents.youAreNext : agents.isWorking)(agent)}
          </p>
        )}
      </div>
      {/* Files on their way are there in a moment. */}
      {doing !== "sending" && (
        <Button variant="outline" onClick={onStop}>
          {common.work.stop}
        </Button>
      )}
      {progress && <HowFar doing={doing} progress={progress} />}
    </div>
  )
}
