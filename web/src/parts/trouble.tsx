import { XIcon } from "lucide-react"
import type { ReactNode } from "react"

import { Alert, AlertAction, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { isBad, type FileLine } from "@/intake"
import { useTexts } from "@/texts"

/** What went wrong, until somebody closes it or does something else. */
export function Trouble({ onClose, children }: { onClose: () => void; children: ReactNode }) {
  const { common } = useTexts()
  return (
    <Alert className="border-destructive/30 bg-destructive-soft pr-9">
      <AlertDescription className="text-foreground">{children}</AlertDescription>
      <AlertAction className="top-1 right-1">
        <Button variant="ghost" size="icon-sm" aria-label={common.close} onClick={onClose}>
          <XIcon />
        </Button>
      </AlertAction>
    </Alert>
  )
}

/** One line for each file that couldn't be used. */
export function BadFiles({ files }: { files: FileLine[] }) {
  const { failures } = useTexts()
  const words = {
    too_large: "tooLarge",
    wrong: "wrongFile",
    damaged: "damagedFile",
    not_readable: "notReadable",
  } as const
  return (
    <ul className="space-y-1">
      {files.filter(isBad).map(({ name, state }, i) => (
        <li key={i} className="wrap-anywhere">
          {failures[words[state as keyof typeof words]](name)}
        </li>
      ))}
      {files.some(({ state }) => state === "wrong") && (
        <li className="text-xs text-muted-foreground">{failures.kinds}</li>
      )}
    </ul>
  )
}
