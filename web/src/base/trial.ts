import { useCallback, useEffect, useMemo, useRef, useState } from "react"

import { whatIf, type Tried } from "@/api"
import type { Facts, FindingKind, ProjectFacts, Refusal, StandingFact } from "@/engine"
import type { FigureScene } from "@/project/scene"
import type { Preview } from "@/stage"
import { wayTo, type Pose } from "./pose"

/** A change that somebody drags or slides, and how to draw it before the engine has answered. */
export type Attempt = Tried & { guess?: (standing: StandingFact) => StandingFact }

/** What the engine has said last, or how the figure stood before. */
interface Known {
  standing: StandingFact
  way: number[] | null
  pose: Pose
}

interface State {
  attempt: Attempt
  known: Known
  /** Null as long as nobody knows. */
  problems: FindingKind[] | null
  refusal: Refusal | null
  /** The figure that was shown meanwhile. */
  on: string
  /** The hand has let go, and the engine makes the figure. */
  isSent: boolean
  /** The figure that comes of it. */
  becomes?: string
}

/** A change that is being tried out: nothing of the project has changed yet. */
export interface Trial extends Pick<State, "problems" | "refusal" | "isSent"> {
  input: Attempt["input"]
  standing: StandingFact
  preview: Preview
}

interface Given {
  facts: ProjectFacts
  /** What is drawn now. */
  shown: FigureScene | null
  /** No change is on its way. */
  isIdle: boolean
  /** The last change was the person's own. */
  isMine: boolean
  change: (attempt: Attempt) => Promise<Facts["set_base"] | null | undefined>
  /** Tells why a change isn't possible. */
  refuse: (attempt: Attempt, why: Refusal) => void
}

const poseOf = ({ recipe: { placement, base } }: ProjectFacts, input: Attempt["input"] = {}): Pose => {
  const { tip_lengthwise, tip_sideways, turn } = placement
  return { tip_lengthwise, tip_sideways, turn, sink_mm: base.sink_mm, ...input }
}

/** Whether a change would leave everything as it is. */
function isNothing({ input }: Attempt, { recipe: { placement, base } }: ProjectFacts): boolean {
  const now: Record<string, unknown> = { ...placement, ...base }
  return Object.entries(input).every(([name, value]) => JSON.stringify(now[name]) === JSON.stringify(value))
}

/**
 * Tries changes of stand, base and name out while a hand is still moving. The drawing follows at once, the engine's words and
 * numbers a moment later. Only `settle` changes the project, in one step.
 */
export function useTrial(given: Given) {
  const { facts, shown, isIdle, isMine } = given
  const [state, setState] = useState<State | null>(null)
  const latest = useRef(given)
  latest.current = given
  /** What the hand wants now. */
  const wanted = useRef<Attempt | null>(null)
  const refused = useRef<{ attempt: Attempt; why: Refusal } | null>(null)
  const isAsking = useRef(false)

  const ask = useCallback(async () => {
    if (isAsking.current) return
    isAsking.current = true
    let asked: Attempt | null = null
    while (wanted.current && wanted.current !== asked) {
      const { facts, shown, isIdle } = latest.current
      // Where the figure moves is told from the one that the engine has made last.
      if (!isIdle || !shown || shown.figure !== facts.figure) break
      asked = wanted.current
      const attempt = asked
      const answer = await whatIf(facts.project, attempt).catch(() => null)
      if (!answer) break
      const { standing, way, problems, refusal } = answer
      refused.current = refusal && { attempt, why: refusal }
      setState((state) => {
        if (!state || state.isSent || state.on !== shown.figure) return state
        const known = standing ? { standing, way, pose: poseOf(facts, attempt.input) } : state.known
        return { ...state, known, refusal, problems: standing ? problems : null }
      })
    }
    isAsking.current = false
  }, [])

  const tryOut = useCallback(
    (attempt: Attempt) => {
      const { facts, shown } = latest.current
      const standing = facts.standing ?? shown?.standing
      if (!shown || !standing) return
      wanted.current = attempt
      setState((state) => {
        const first = { known: { standing, way: null, pose: poseOf(facts) }, problems: null, refusal: null }
        return { ...first, ...state, attempt, on: shown.figure, isSent: false, becomes: undefined }
      })
      void ask()
    },
    [ask],
  )
  const takeBack = useCallback(() => {
    wanted.current = null
    setState(null)
  }, [])
  const settle = useCallback(async () => {
    const attempt = wanted.current
    if (!attempt) return
    wanted.current = null
    const { facts, change, refuse } = latest.current
    if (isNothing(attempt, facts)) return setState(null)
    if (refused.current?.attempt === attempt) {
      refuse(attempt, refused.current.why)
      return setState(null)
    }
    setState((state) => state && { ...state, isSent: true })
    const result = await change(attempt)
    setState((state) => {
      if (state?.attempt !== attempt) return state
      const { shown } = latest.current
      return result?.figure && result.figure !== shown?.figure ? { ...state, becomes: result.figure } : null
    })
  }, [])

  const now = shown?.figure
  // One's own change was drawn already. The figure that comes of it takes its place in the same moment.
  const isOver = !!state && state.on !== now && (state.becomes !== undefined || !isMine)
  useEffect(() => {
    if (!state || !now || state.on === now) return
    if (isOver) {
      // A new change may have begun meanwhile.
      if (state.isSent) setState(null)
      else takeBack()
    } else {
      const standing = facts.standing ?? state.known.standing
      setState({ ...state, on: now, known: { standing, way: null, pose: poseOf(facts) } })
      void ask()
    }
  }, [now])
  useEffect(() => {
    // The first answer had to wait until the engine was done.
    if (isIdle && facts.figure === now) void ask()
  }, [isIdle, facts.figure, now, ask])

  const trial = useMemo(
    () => (state && shown && !isOver ? drawn(state, facts, shown) : null),
    [state, facts, shown, isOver],
  )
  return { trial, tryOut, settle, takeBack }
}

function drawn(
  { attempt, known, problems, refusal, on, isSent }: State,
  facts: ProjectFacts,
  shown: FigureScene,
): Trial {
  const { input, guess } = attempt
  const standing = guess ? guess(known.standing) : known.standing
  const { middle, thickness_mm } = known.standing.base ?? { middle: [0, 0], thickness_mm: 0 }
  const way = wayTo(known.pose, poseOf(facts, input), known.way, [...(middle as [number, number]), thickness_mm])
  const from = shown.standing ?? known.standing
  return {
    input,
    standing,
    problems,
    refusal,
    isSent,
    preview: { from, to: standing, way: on === shown.figure ? way : null },
  }
}
