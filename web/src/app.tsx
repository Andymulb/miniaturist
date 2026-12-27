import { useEffect, useState } from "react"

import { addressOf, go, useAddress } from "@/address"
import type { FileLine } from "@/intake"
import { useLive } from "@/live"
import { Lost } from "@/lost"
import { ProjectPage } from "@/project"
import { StartPage, type Notice } from "@/start"

/** The start page or an open project, and over it a card if the engine isn't there. */
export function App() {
  const { state, now, isRemote } = useLive()
  const { project, step, work } = useAddress()
  const [notice, setNotice] = useState<Notice | null>(null)
  /** Files that couldn't be used when the person started a project. The project shows them. */
  const [bad, setBad] = useState<{ project: string; files: FileLine[] } | null>(null)
  const isLost = state === "ended" || state === "no_key"

  const [leaveProject] = useState(() => () => {
    setNotice("gone")
    go(addressOf(), true)
  })
  useEffect(() => {
    if (!work || !now) return
    const asked = now.works.find((it) => it.work === work)
    if (!asked) setNotice("question_gone")
    go(addressOf(asked?.project ?? undefined), true)
  }, [work, now])
  useEffect(() => {
    if (!project) setBad(null)
    else setNotice(null)
  }, [project])

  const start = (project: string, files: FileLine[]) => {
    setBad({ project, files })
    go(addressOf(project))
  }
  return (
    <>
      <div inert={isLost} className={isLost ? "opacity-40" : undefined}>
        {project ? (
          <ProjectPage
            key={project}
            id={project}
            step={step}
            badFiles={bad?.project === project ? bad.files : []}
            onGone={leaveProject}
          />
        ) : (
          <StartPage notice={notice} onNoticeSeen={() => setNotice(null)} onStarted={start} />
        )}
      </div>
      {isLost && <Lost state={state} isRemote={isRemote} />}
    </>
  )
}
