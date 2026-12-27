import { cn } from "cn"
import { AlertTriangleIcon, CheckIcon, CircleDashedIcon, CircleIcon, OctagonAlertIcon } from "lucide-react"

const SIGNS = {
  problem: [OctagonAlertIcon, "text-destructive"],
  warning: [AlertTriangleIcon, "text-warning"],
  /** Not measured. Dashed, like the ring of a guess on the figure. */
  guess: [CircleDashedIcon, "text-warning"],
  passed: [CheckIcon, "text-primary"],
  /** Nobody has looked yet. */
  unknown: [CircleIcon, "text-muted-foreground"],
} as const
export type Tone = keyof typeof SIGNS

/** The sign in front of a line. The words beside it say the same, so nobody has to see it. */
export function Sign({ tone, className }: { tone: Tone; className?: string }) {
  const [Icon, color] = SIGNS[tone]
  return <Icon aria-hidden className={cn("mt-0.5 size-4 shrink-0", color, className)} />
}
