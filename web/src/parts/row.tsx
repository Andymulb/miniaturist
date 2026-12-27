import { cn } from "cn"
import type { ComponentProps, ReactNode } from "react"

import { Sign, type Tone } from "./sign"

interface RowProps extends Omit<ComponentProps<"button">, "title"> {
  tone: Tone
  title: ReactNode
  /** What it means, in a second line. */
  more?: ReactNode
  chosen?: boolean
  /** At the right end. */
  end?: ReactNode
}

/** A line of a list that leads to a place: a sign, what is there, and what it means. */
export function Row({ tone, title, more, chosen, end, className, ...props }: RowProps) {
  return (
    <button
      type="button"
      aria-pressed={chosen}
      className={cn(
        "flex w-full gap-2.5 rounded-md px-2 py-1.5 touch:py-3 text-left outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring aria-pressed:bg-accent",
        className,
      )}
      {...props}
    >
      <Sign tone={tone} />
      <span className="min-w-0 flex-1">
        <span className="block font-medium">{title}</span>
        {more && <span className="block text-xs text-pretty text-muted-foreground">{more}</span>}
      </span>
      {end}
    </button>
  )
}
