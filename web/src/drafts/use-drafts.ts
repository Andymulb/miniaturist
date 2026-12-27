import { useEffect, useMemo, useRef, useState } from "react"

import { run, Unreachable } from "@/api"
import type { Doing, DraftFact, Progress, ProjectFacts, WorkNow } from "@/engine"
import { useLive } from "@/live"

/** Drafts that are being made. */
export interface Drafting {
  doing: Doing
  progress: Progress | null
  /** Id of the work. For a moment it has none yet. */
  work?: string
}

/** The way from a photo to a 3D model. */
export interface Drafts {
  /** The drafts to choose from. */
  all: DraftFact[]
  drafting: Drafting | null
  /** Id of the photo that they come from. Null if that isn't known yet. */
  photo: string | null
  /** Number of the draft that the person has chosen. */
  chosen: number | null
  choose: (draft: number) => void
  /** The person looks at the photo and its outline again, although there are drafts. */
  isAtPhoto: boolean
  goToPhoto: (isAtPhoto: boolean) => void
  /** Makes the first three from a photo, or three more. */
  make: (photo: string, more?: boolean) => void
  stop: () => void
}

type Fail = (error: unknown, operation?: WorkNow["operation"]) => void

/** Whether it takes minutes, so that somebody may close the page meanwhile. */
const isLong = ({ operation, is_beside }: WorkNow) =>
  operation === "make_drafts" || operation === "finish_draft" || is_beside

export function useDrafts({ project, drafts, photos }: ProjectFacts, forgive: () => void, fail: Fail): Drafts {
  const { now } = useLive()
  const [isStarting, setStarting] = useState(false)
  const [isAtPhoto, goToPhoto] = useState(false)
  const [asked, setAsked] = useState<string | null>(null)
  const [chosen, choose] = useState<number | null>(null)

  const works = useMemo(
    () => now?.works.filter((it) => it.project === project && it.doing && isLong(it)) ?? [],
    [now, project],
  )
  // Whoever opens the page while work goes on also wants to hear why it failed. An agent hears that itself.
  const followed = useRef(new Set<string>())
  useEffect(() => {
    for (const { work, by, operation } of works) {
      if (by.kind === "agent" || followed.current.has(work)) continue
      followed.current.add(work)
      run("wait", { work }).catch((error: unknown) => {
        // The work may still go on when the connection is back.
        if (error instanceof Unreachable) followed.current.delete(work)
        else fail(error, operation)
      })
    }
  }, [works, fail])

  const made = works.filter(({ operation }) => operation === "make_drafts")
  const work = made.find(({ doing }) => doing !== "waiting") ?? made[0]
  const drafting: Drafting | null = work ? { ...work, doing: work.doing! } : null

  // As soon as the first draft of another photo is there, the engine shows those.
  const all = useMemo(() => drafts.filter(({ photo }) => !asked || photo === asked), [drafts, asked])
  const isThere = all.some(({ number }) => number === chosen)
  const first = all[0]?.id.replace(/-\d+$/, "")
  useEffect(() => choose(null), [first])

  return {
    all,
    drafting: drafting ?? (isStarting ? { doing: "starting", progress: null } : null),
    photo: all[0]?.photo ?? asked ?? (photos.length === 1 ? photos[0].id : null),
    chosen: isThere ? chosen : null,
    choose,
    isAtPhoto,
    goToPhoto,
    make: (photo, more = false) => {
      forgive()
      setAsked(photo)
      goToPhoto(false)
      setStarting(true)
      run("make_drafts", { project, photo, more })
        // If the connection breaks, the work goes on, and the page finds it again.
        .catch((error: unknown) => error instanceof Unreachable || fail(error, "make_drafts"))
        .finally(() => {
          setStarting(false)
          setAsked(null)
        })
    },
    stop: () => {
      // Whoever stops it wants no drafts at all. If an agent has asked for the same ones, they would only go on for that.
      for (const { work } of made) void run("cancel", { work }).catch(fail)
    },
  }
}
