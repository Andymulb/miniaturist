import type { ReactNode } from "react"

import { photoAnswer, printAnswer, type InWords } from "@/answers"
import { Sign } from "@/parts/sign"
import { useTexts } from "@/texts"
import { useBench } from "./bench"

/** Both questions of the app with their answers, always in sight. A click opens the list behind an answer, or lets one add the photo that it lacks. */
export function Answers() {
  const { facts, working, goTo, show, painting, chooseFiles } = useBench()
  const t = useTexts()
  const print = printAnswer(facts, !!working, t)
  const photo = photoAnswer(facts, !!working, t)
  const open = (view: "figure" | "photo") => {
    goTo("repair")
    show(view)
  }
  // Whoever paints would lose the strokes by a click.
  const isStill = !!painting
  return (
    <>
      <Answer question={t.repair.question} {...print} isStill={isStill} onClick={() => open("figure")} />
      <Answer
        question={t.photo.question}
        {...photo}
        isStill={isStill}
        onClick={() => (facts.photos.length > 0 ? open("photo") : chooseFiles())}
      />
    </>
  )
}

interface AnswerProps extends InWords {
  question: ReactNode
  /** Only to be read. */
  isStill: boolean
  onClick: () => void
}

function Answer({ question, tone, words, more, isStill, onClick }: AnswerProps) {
  return (
    <button
      disabled={isStill}
      onClick={onClick}
      className="flex min-w-0 flex-col justify-center gap-0.5 px-5 tight:px-3 text-left outline-none enabled:hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring focus-visible:ring-inset"
    >
      <span className="flex w-full justify-between gap-4 text-xs text-muted-foreground tight:sr-only">
        <span className="shrink-0">{question}</span>
        {more && <span className="hidden truncate xl:inline">{more}</span>}
      </span>
      <span
        className="flex gap-2 text-base leading-5 font-medium tight:items-center tight:text-xs tight:leading-4 tight:[&>svg]:mt-0"
        aria-live="polite"
      >
        <Sign tone={tone} />
        <span className="line-clamp-2">{words}</span>
      </span>
      {more && <span className="w-full truncate text-xs text-muted-foreground xl:hidden tight:sr-only">{more}</span>}
    </button>
  )
}
