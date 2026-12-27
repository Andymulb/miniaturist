import { useEffect, useState } from "react"

import type { Address } from "@/address"
import { Failed, run } from "@/api"
import type { ProjectFacts } from "@/engine"
import { failureWords, refusedBy } from "@/failures"
import { TopBar } from "@/frame"
import type { FileLine } from "@/intake"
import { useLive } from "@/live"
import { Menu } from "@/menu"
import { useTexts } from "@/texts"
import { useTitle } from "@/title"
import { OpenProject } from "./open"

interface ProjectPageProps {
  id: string
  step: Address["step"]
  /** Files that couldn't be used when the project began. */
  badFiles: FileLine[]
  /** There is no such project. */
  onGone: () => void
}

/** A project, as soon as its facts are there. They are asked for again whenever anything has changed. */
export function ProjectPage({ id, onGone, ...rest }: ProjectPageProps) {
  const t = useTexts()
  const changes = useLive().now?.changes
  const [known, setKnown] = useState<{ facts: ProjectFacts; changes: number } | null>(null)
  const [failed, setFailed] = useState<unknown>(null)

  useEffect(() => {
    // Until the engine answers for the first time, nobody knows whether it is there.
    if (changes === undefined) return
    let isOver = false
    run("get_project", { project: id }).then(
      (facts) => {
        if (isOver) return
        setKnown({ facts, changes })
        setFailed(null)
      },
      (error: unknown) => {
        if (isOver || !(error instanceof Failed)) return
        if (error.why.refusal === "no_project") onGone()
        else setFailed(error)
      },
    )
    return () => void (isOver = true)
  }, [id, changes, onGone])
  useTitle(known?.facts.name)

  if (known) return <OpenProject facts={known.facts} isUpToDate={known.changes === changes} {...rest} />
  return (
    <>
      <TopBar>
        <span className="ml-auto">
          <Menu />
        </span>
      </TopBar>
      {failed !== null && (
        <main className="mx-auto max-w-xl p-10">
          <h1 className="text-xl font-medium">{t.start.damaged}</h1>
          <p className="mt-2 text-muted-foreground">{failureWords(refusedBy(failed), t)}</p>
        </main>
      )}
    </>
  )
}
