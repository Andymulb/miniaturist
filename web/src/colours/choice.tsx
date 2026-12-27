import type { ReactNode } from "react"

import { Toggle } from "@/components/ui/toggle"

/** One of a few buttons beside each other, of which one counts. */
export function Choice(props: { isChosen: boolean; isDisabled?: boolean; onChoose: () => void; children: ReactNode }) {
  return (
    <Toggle
      variant="outline"
      className="h-auto min-h-8 w-full border-border py-1 whitespace-normal aria-pressed:border-primary aria-pressed:bg-accent dark:border-input"
      pressed={props.isChosen}
      disabled={props.isDisabled}
      onPressedChange={() => props.isChosen || props.onChoose()}
    >
      {props.children}
    </Toggle>
  )
}
