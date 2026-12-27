import { ChevronRightIcon } from "lucide-react"
import type { ReactNode } from "react"

import { CollapsibleTrigger } from "@/components/ui/collapsible"

/** The line that unfolds what most people don't need. */
export const FoldTitle = ({ children }: { children: ReactNode }) => (
  <CollapsibleTrigger className="group -mx-1.5 flex items-center gap-1 rounded-md px-1.5 py-1 touch:min-h-11 font-medium outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring">
    <ChevronRightIcon aria-hidden className="size-4 transition-transform group-data-panel-open:rotate-90" />
    {children}
  </CollapsibleTrigger>
)
