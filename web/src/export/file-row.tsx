import { BoxIcon, ImageIcon } from "lucide-react"
import type { ReactNode } from "react"

import type { Kind } from "./out"

/** One of the three files of an export. */
export function FileRow({ kind, children }: { kind: Kind; children: ReactNode }) {
  const Icon = kind === "png" ? ImageIcon : BoxIcon
  return (
    <li className="flex items-center gap-2.5">
      <Icon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
      {children}
    </li>
  )
}
