import { useMemo } from "react"

import type { Asks, WorkNow } from "@/engine"
import { useLive } from "@/live"

/** Work of an agent that waits for a click of the person. */
export type Question = WorkNow & { asks: Asks; project: string }

/** Everything that agents want to know right now. */
export function useQuestions(): Question[] {
  const { now } = useLive()
  return useMemo(() => now?.works.filter((work): work is Question => !!work.asks && !!work.project) ?? [], [now])
}

/** The question about a project, if there is one. A newer one always takes its place. */
export const useAsked = (project: string) => useQuestions().find((question) => question.project === project)
