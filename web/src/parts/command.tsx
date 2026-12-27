import { CheckIcon, CopyIcon } from "lucide-react"
import { useState } from "react"

import { Button } from "@/components/ui/button"
import { useTexts } from "@/texts"

/** Something to type elsewhere, such as a command for the terminal, with a button that copies it. */
export function Command({ children, autoFocus }: { children: string; autoFocus?: boolean }) {
  const { common } = useTexts()
  const [isCopied, setCopied] = useState(false)
  const copy = async () => {
    await navigator.clipboard.writeText(children)
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }
  return (
    <div className="flex items-center gap-2 rounded-lg bg-muted py-1.5 pr-1.5 pl-3">
      <code className="min-w-0 flex-1 font-mono text-sm wrap-anywhere select-all">{children}</code>
      <Button
        variant="outline"
        size="icon-sm"
        autoFocus={autoFocus}
        onClick={copy}
        aria-label={`${common.copy}: ${children}`}
      >
        {isCopied ? <CheckIcon /> : <CopyIcon />}
        <span aria-live="polite" className="sr-only">
          {isCopied && common.copied}
        </span>
      </Button>
    </div>
  )
}
