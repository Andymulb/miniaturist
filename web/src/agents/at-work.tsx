import { cn } from "cn"
import { MessageCircleQuestionIcon } from "lucide-react"

import { addressOf } from "@/address"
import { buttonVariants } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { doingWords } from "@/drafts/drafts"
import { whoIs } from "@/history/words"
import { useLive } from "@/live"
import { useLasting } from "@/parts/lasting"
import { useTexts } from "@/texts"
import { useQuestions } from "./asked"

/** In the top bar: what agents do right now, or that one of them asks something about another figure. */
export function AtWork({ project }: { project?: string }) {
  const { now } = useLive()
  const t = useTexts()
  const { agents } = t
  const question = useQuestions().find((it) => it.project !== project)
  const works = now?.works.filter(({ by, doing }) => by.kind === "agent" && doing) ?? []
  const work = works.find((it) => it.project === project) ?? works.find((it) => it.project)
  const isLong = useLasting(!!work)

  if (question) {
    return (
      <a
        href={addressOf(question.project)}
        className={cn(buttonVariants({ variant: "outline" }), "min-w-0 border-primary dark:border-primary")}
      >
        <MessageCircleQuestionIcon className="text-primary" />
        <span className="truncate">{agents.asksElsewhere(whoIs(question.by, t), question.asks.name)}</span>
      </a>
    )
  }
  if (!work || !isLong || !project) return null
  const who = whoIs(work.by, t)
  const isHere = work.project === project
  return (
    <span className="flex min-w-0 items-center gap-2 px-2 text-xs text-muted-foreground">
      <Spinner className="size-3.5 shrink-0" />
      {isHere ? (
        <span className="truncate">{agents.doing(who, doingWords(work.doing!, work.progress, t))}</span>
      ) : (
        <a
          href={addressOf(work.project!)}
          className="truncate rounded-sm underline-offset-3 outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring"
        >
          {agents.isWorkingElsewhere(who)}
        </a>
      )}
    </span>
  )
}
