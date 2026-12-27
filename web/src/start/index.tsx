import { useEffect, useRef, useState } from "react"

import { AtWork } from "@/agents/at-work"
import { Failed, run } from "@/api"
import type { ProjectLine } from "@/engine"
import { failureWords, refusedBy, type Refused } from "@/failures"
import { TopBar } from "@/frame"
import { isBad, nameFor, takeChosen, takeIn, type FileLine } from "@/intake"
import { useLive } from "@/live"
import { Menu } from "@/menu"
import { chooseFiles, DropArea } from "@/parts/drop-area"
import { BadFiles, Trouble } from "@/parts/trouble"
import { useTexts } from "@/texts"
import { useTitle } from "@/title"
import { FileList } from "./file-list"
import { Projects } from "./projects"
import { Welcome } from "./welcome"

/** Why somebody is here who wanted to go elsewhere. */
export type Notice = "gone" | "question_gone"

interface StartPageProps {
  notice: Notice | null
  onNoticeSeen: () => void
  /** The project exists. Its figure isn't finished yet. `files` are all of the drop, also those that weren't used. */
  onStarted: (project: string, files: FileLine[]) => void
}

/** All figures, and the way to a new one: drop the files, that's all. */
export function StartPage({ notice, onNoticeSeen, onStarted }: StartPageProps) {
  const t = useTexts()
  const { now } = useLive()
  const projects = useProjects(now?.changes)
  useTitle()
  const [files, setFiles] = useState<FileLine[]>([])
  const [isTaking, setTaking] = useState(false)
  const [creation, setCreation] = useState<string | null>(null)
  const [refused, setRefused] = useState<Refused | null>(null)

  // The news know the project long before its figure is finished.
  const creating = now?.works.find(({ work }) => work === creation)
  const latest = useRef<FileLine[]>([])
  /** Somebody has opened a figure meanwhile. Then the new one waits in the list. */
  const isLeft = useRef(false)
  useEffect(() => {
    isLeft.current = false
    return () => void (isLeft.current = true)
  }, [])
  const start = (project: string) => {
    if (!isLeft.current) onStarted(project, latest.current)
    isLeft.current = true
  }
  useEffect(() => {
    if (creating?.project) start(creating.project)
  }, [creating?.project])

  const begin = async (chosen: File[]) => {
    if (isTaking) return
    onNoticeSeen()
    setRefused(null)
    setTaking(true)
    const create = async (paths: string[], taken: File[]) => {
      const { project } = await run("create_project", { name: nameFor(taken), files: paths }, setCreation)
      start(project)
    }
    const show = (lines: FileLine[]) => {
      latest.current = lines
      setFiles(lines)
    }
    await takeIn(chosen, create, show).catch((error: unknown) => {
      // The project is there even if no figure comes out of the 3D model. Its page says why and what to do.
      if (error instanceof Failed && error.why.project) start(error.why.project)
      else setRefused(refusedBy(error, "create_project"))
    })
    setTaking(false)
    setCreation(null)
  }
  const choose = () => chooseFiles(begin)
  useEffect(() => {
    const brought = takeChosen()
    if (brought.length > 0) void begin(brought)
  }, [])

  return (
    <div className="flex h-dvh flex-col">
      <TopBar>
        <span className="ml-auto" />
        <AtWork />
        <Menu />
      </TopBar>
      <main className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-5xl space-y-6 px-6 py-10 lg:py-14">
          {notice && (
            <Trouble onClose={onNoticeSeen}>{notice === "gone" ? t.failures.no_project : t.start.questionGone}</Trouble>
          )}
          {refused && <Trouble onClose={() => setRefused(null)}>{failureWords(refused, t)}</Trouble>}
          {!isTaking && files.some(isBad) && (
            <Trouble onClose={() => setFiles([])}>
              <BadFiles files={files} />
            </Trouble>
          )}
          {isTaking ? (
            <FileList files={files} doing={creating?.doing ?? "sending"} />
          ) : (
            projects &&
            (projects.length > 0 ? (
              <Projects projects={projects} onNew={choose} onFail={(error) => setRefused(refusedBy(error))} />
            ) : (
              <Welcome onChoose={choose} />
            ))
          )}
        </div>
      </main>
      <DropArea words={isTaking ? t.start.dropLater : t.start.dropNew} onFiles={begin} />
    </div>
  )
}

/** All projects, the last used first. Undefined until the engine has told them. */
function useProjects(changes: number | undefined) {
  const [projects, setProjects] = useState<ProjectLine[]>()
  useEffect(() => {
    if (changes === undefined) return
    let isOver = false
    run("list_projects", {}).then(
      ({ projects }) => isOver || setProjects(projects),
      () => {},
    )
    return () => void (isOver = true)
  }, [changes])
  return projects
}
