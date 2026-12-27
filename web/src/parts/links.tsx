import type { ReactNode } from "react"

import { Button } from "@/components/ui/button"

/** What one can do about a sentence, below it. */
export const Links = ({ children }: { children: ReactNode }) => (
  <span className="mt-0.5 flex flex-wrap gap-x-4">{children}</span>
)

export function Link({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return (
    <Button variant="link" className="h-6 touch:h-11 rounded-sm border-0 px-0 text-xs" onClick={onClick}>
      {children}
    </Button>
  )
}
