import { cn } from "cn"
import type { ReactNode } from "react"

import { addressOf } from "@/address"
import { Logo } from "@/parts/logo"

/** The mark and the name of the app, which leads to all figures, and whatever belongs beside it. */
export function TopBar({ children }: { children?: ReactNode }) {
  return (
    <header className="flex h-12 shrink-0 items-center gap-2 border-b px-4 narrow:gap-1.5 narrow:pr-2">
      <a
        href={addressOf()}
        className="-mx-1.5 flex items-center touch:min-h-11 gap-2 rounded-md px-1.5 py-0.5 text-md font-medium outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring"
      >
        <Logo className="size-3.5" />
        <span className={children ? "narrow:sr-only" : undefined}>Miniaturist</span>
      </a>
      {children}
    </header>
  )
}

interface FrameProps {
  /** Beside the name of the app, 48 px high. */
  bar?: ReactNode
  /** The steps, on the left, or what has to happen before them. */
  steps: ReactNode
  /** Between the figure and the answers, for the question of an agent. */
  question?: ReactNode
  /** Both answers, 84 px high, side by side below the figure. */
  answers?: ReactNode
  /** The figure's room. */
  children: ReactNode
  /** In a narrow window, a photo or the drafts need more of it than the figure. */
  isLarge?: boolean
  /** Somebody paints a cut-out. A small window has better use for the place of the answers. */
  isPainting?: boolean
}

/** The window of an open project: three parts that never move. On a phone, the figure stands above its steps. */
export function Frame({ bar, steps, question, answers, children, isLarge, isPainting }: FrameProps) {
  return (
    <div className="flex h-dvh flex-col overflow-hidden">
      <TopBar>{bar}</TopBar>
      <div className="grid min-h-0 flex-1 grid-cols-[20rem_minmax(0,1fr)] xl:grid-cols-[23rem_minmax(0,1fr)] narrow:flex narrow:flex-col-reverse">
        <div className="flex min-h-0 flex-col border-r narrow:flex-1 narrow:border-t narrow:border-r-0">{steps}</div>
        <main
          className={cn(
            "flex min-h-0 flex-col narrow:shrink-0",
            isLarge ? "narrow:h-[58%]" : "narrow:h-[46%] narrow:short:h-[44%]",
          )}
        >
          <div className="relative min-h-0 flex-1">{children}</div>
          {question}
          {answers && (
            <div
              className={cn(
                "grid h-21 shrink-0 grid-cols-2 divide-x border-t tight:h-11",
                isPainting && "tight:hidden",
              )}
            >
              {answers}
            </div>
          )}
        </main>
      </div>
    </div>
  )
}
