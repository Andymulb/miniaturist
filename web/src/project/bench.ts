import { createContext, use, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react"

import { addressOf, DRAFTS, go, type Step } from "@/address"
import { whereIs } from "@/agents/changes"
import { Failed, run, Unreachable } from "@/api"
import { showPart } from "@/base/view"
import { useTrial, type Attempt, type Trial } from "@/base/trial"
import { partInNeed } from "@/base/faults"
import { piecesOf, type Piece } from "@/colours/palette"
import { useSpot, type Spots } from "@/colours/spot"
import { isCounted } from "@/colours/words"
import { useDrafts, type Drafts } from "@/drafts/use-drafts"
import type {
  ColoursFact,
  Doing,
  Exported,
  Facts,
  HistoryEntry,
  Operations,
  Part,
  Progress,
  ProjectFacts,
  WorkNow,
} from "@/engine"
import { refusedBy, type Refused } from "@/failures"
import { takeIn, type FileLine } from "@/intake"
import { useLive } from "@/live"
import { modelInUse, viewsOf, type View } from "@/next"
import { chooseFiles, MODELS } from "@/parts/drop-area"
import { differencesIn } from "@/photo/match"
import { planAt, planFor, type Plan } from "@/repair/plan"
import type { Place, Stage } from "@/stage"
import { useScene, type Scene } from "./scene"

/** What a person has chosen on the figure, or in the list beside it. */
export type Chosen = { problem: string } | { place: Place } | { photo: string; difference: number }

/** What is going on with this project, and for whom. Drafts are made beside it, see `Bench.drafts`. */
export interface Working {
  doing: Doing | "sending"
  /** Only while the AI model works. */
  progress: Progress | null
  /** Name of the agent that asked for it. Null for the person. */
  agent: string | null
  /** Id of the work. Files on their way have none yet. */
  work?: string
  /** The figure will be another one afterwards. */
  isChange: boolean
  /** Something that the person asked for waits until the agent is ready. */
  isNext?: boolean
}

/** Everything that the parts of an open project share. Each part gets it with `useBench`. */
export interface Bench {
  facts: ProjectFacts
  /** False while newer facts are on their way. */
  isUpToDate: boolean
  step: Step
  /** The way to a 3D model is open instead of the steps. Without a model there is nothing else. */
  isAtModel: boolean
  /** Opens it for a figure that has a model already, to choose another draft. */
  goToDrafts: () => void
  drafts: Drafts
  /** Opens a step. What the person has typed into the present one is written first. If that can't be, the step stays open. */
  goTo: (step: Step) => void
  /** Writes what was typed. Returns whether that worked. */
  beforeLeaving: { current: (() => Promise<boolean>) | null }
  /** What is open in step 3. */
  part: Part
  /**
   * Opens a part of step 3, and the step with it, and flies to where one sees that part best. With the id of a figure, it
   * waits until that one is there.
   */
  openPart: (part: Part, figure?: string | null) => void
  /** Flies there again as soon as the figure is there that came of a change. */
  showResult: (result: { figure?: string | null } | null | undefined) => void
  /** The colours of the figure for step 4. While the next ones are counted, the last ones of the same 3D model stay, so that nothing jumps. */
  colours: ColoursFact | null
  /** What gets the colour in step 4. */
  piece: Piece
  openPiece: (piece: Piece) => void
  /** The place on the figure that gets another colour in step 4. */
  spots: Spots
  /** What a hand is changing at the moment. Nothing of it counts yet. */
  trial: Trial | null
  /** Tries a change of stand, base or name out, as often as a hand moves. */
  tryOut: (attempt: Attempt) => void
  /** The hand lets go: the last try counts, as one change. */
  settle: () => void
  /** Forgets the try. */
  takeBack: () => void
  view: View
  /** Shows another view, for "photo" also a certain photo. Red and blue go. */
  show: (view: View, photo?: string) => void
  /** What the stage shows. For a moment it can be another view than `view`, because meshes take a while to load. */
  scene: Scene | null
  isLoading: boolean
  /** For `look` and `lookAt`. */
  stage: Stage | null
  setStage: (stage: Stage | null) => void
  chosen: Chosen | null
  /** Chooses a place or a problem. Red and blue go. */
  choose: (chosen: Chosen | null) => void
  /** Chooses something and flies there, in the view that it belongs to. */
  open: (chosen: Chosen) => void
  /** Flies to a place on the figure without choosing it. */
  lookAt: (place: Place) => void
  /** What a repair at the chosen place or problem would do. */
  plan: Plan | null
  adjust: (change: Partial<Plan>) => void
  /** Shows what a change from the history did. Red and blue stay if they are there. */
  showChange: (change: HistoryEntry) => void
  /** The places of that change, as long as the same figure stands on the mat. */
  shown: Place[]
  working: Working | null
  /** The work that makes colours from the photo. It takes minutes, and everything else can be done meanwhile. */
  colouring: Working | null
  stopColouring: () => void
  /** Why the last change didn't work. */
  refused: Refused | null
  /** The files of the last drop, also those that couldn't be used. */
  files: FileLine[]
  /** Takes the failures away. */
  forgive: () => void
  /** Tells the person that something didn't work. */
  fail: (error: unknown) => void
  /**
   * Runs an operation on this project. It returns its facts, null if it was refused, or undefined if the engine went away
   * meanwhile; `Foot` tells the person why. The new state arrives in `facts` by itself. The input may have to be made
   * first, such as a file that has to be sent.
   */
  change: <O extends ProjectOperation>(
    operation: O,
    input: InputOf<O> | Promise<InputOf<O>>,
  ) => Promise<Facts[O] | null | undefined>
  /** What this window has exported last. Only this answer tells which slicer has opened it. */
  exported: Exported | null
  /** Stops the work that `working` tells of. */
  stop: () => void
  /** What the person left as it is, see `whatNext`. */
  left: ReadonlySet<string>
  leave: (what: string) => void
  /** Id of the photo whose cut-out is being corrected. */
  painting: string | null
  paint: (photo: string | null) => void
  /** The person turns the raw model until it stands upright. */
  isTurningUp: boolean
  turnUp: (isTurning: boolean) => void
  addFiles: (files: File[]) => void
  /** Lets the person choose files from the disk and adds them. */
  chooseFiles: () => void
  /** The same, but only for 3D models. */
  chooseModel: () => void
}

type ProjectOperation = {
  [O in keyof Operations]: Operations[O] extends { project: string } ? O : never
}[keyof Operations]
export type InputOf<O extends ProjectOperation> = Omit<Operations[O], "project">

export const BenchContext = createContext<Bench | null>(null)
export const useBench = () => use(BenchContext)!

interface Given {
  facts: ProjectFacts
  isUpToDate: boolean
  step: Step
  isAtModel: boolean
  badFiles: FileLine[]
}

export function useNewBench({ facts, isUpToDate, step, isAtModel, badFiles }: Given): Bench {
  const { project, figure } = facts
  const [wanted, setView] = useState<View>("figure")
  const views = viewsOf(facts)
  const isAlone = isAtModel && views.photo
  const view = isAlone ? "photo" : views[wanted] ? wanted : views.figure ? "figure" : "photo"
  const [photo, setPhoto] = useState<string>()
  const [stage, setStage] = useState<Stage | null>(null)
  const [choice, setChoice] = useState<Choice | null>(null)
  const [part, setPart] = useState<Part>(() => partInNeed(facts) ?? "name")
  const [openedPiece, openPiece] = useState<Piece>("figure")
  const [target, setTarget] = useState<Target | null>(null)
  const [refused, setRefused] = useState<Refused | null>(null)
  const [left, setLeft] = useState<ReadonlySet<string>>(new Set())
  const [painting, paint] = useState<string | null>(null)
  const [isTurningUp, setTurningUp] = useState(false)
  /** The changes of this window that have no answer yet, and those of them that make colours from the photo. */
  const [asked, setAsked] = useState({ all: 0, colours: 0 })
  const [files, setFiles] = useState(badFiles)
  const [exported, setExported] = useState<Exported | null>(null)
  const [isSending, setSending] = useState(false)
  const [shown, setShown] = useState<{ places: Place[]; figure: string | null } | null>(null)

  const beforeLeaving: Bench["beforeLeaving"] = useRef(null)
  const isStopped = useRef(false)
  const fail = useCallback((error: unknown, operation?: keyof Operations, input?: unknown) => {
    // When the program has ended, the page says so already. But a change of the person may be lost, and after an update the
    // program is back before anybody notices. A check begins again by itself.
    if (error instanceof Unreachable && (!operation || operation === "check_print")) return
    const refused = refusedBy(error, operation, input)
    // The page shows by itself that nothing more is made: somebody stopped it, or has chosen another draft.
    if (refused.why.refusal === "stopped" && operation && LONG.includes(operation)) return
    // Whoever stopped work knows that it isn't finished.
    if (!isStopped.current) setRefused(refused)
  }, [])
  const forgive = useCallback(() => {
    setRefused(null)
    setFiles([])
  }, [])
  /** That a repair had nothing to do at a place doesn't matter any more when the person tries something else. */
  const forgetPlace = () => setRefused((refused) => (refused?.why.refusal === "no_effect" ? null : refused))
  const { scene, isLoading, clear } = useScene(facts, view, photo, isAlone, fail)

  const { now } = useLive()
  const works = useMemo(
    () => now?.works.filter((it) => it.project === project && it.doing && it.operation !== "make_drafts") ?? [],
    [now, project],
  )
  const beside = works.filter((it) => it.is_beside)
  const running = asked.all - Math.min(asked.colours, beside.filter(({ by }) => by.kind === "person").length)
  const working = workingNow(works.filter((it) => !it.is_beside), isSending, running)
  const colouring = workingNow(beside, false, 0)

  /** Like `change`, but it throws. */
  const attempt = useCallback(
    async <O extends ProjectOperation>(operation: O, input: InputOf<O> | Promise<InputOf<O>>) => {
      isStopped.current = false
      if (!WITHOUT_CHANGE.includes(operation)) {
        clear()
        setShown(null)
      }
      const makesColours = "colours" in input ? input.colours === true : "figure" in input && input.figure === "photo"
      const count = (by: number) =>
        setAsked(({ all, colours }) => ({ all: all + by, colours: makesColours ? colours + by : colours }))
      count(1)
      try {
        const result = await run(operation, { ...(await input), project } as Operations[O])
        // After a refusal it stays, so that one can try something else at the same place.
        if (operation !== "set_colours") setChoice((choice) => (choice?.figure === figure ? null : choice))
        if (operation === "export") setExported(result as Exported)
        return result
      } finally {
        count(-1)
      }
    },
    [project, figure, clear],
  )
  const change: Bench["change"] = useCallback(
    async (operation, input) => {
      forgive()
      return attempt(operation, input).catch((error: unknown) => {
        fail(error, operation, input)
        return error instanceof Unreachable ? undefined : null
      })
    },
    [attempt, fail, forgive],
  )
  const by = facts.history.findLast(({ undone }) => !undone)?.by.kind
  const { trial, tryOut, settle, takeBack } = useTrial({
    facts,
    shown: scene?.view === "figure" ? scene : null,
    isIdle: running === 0,
    isMine: by === "person",
    change: ({ operation, input }) => change(operation, input),
    refuse: ({ operation, input }, why) => fail(new Failed(why, ""), operation, input),
  })
  useEffect(() => {
    // What a hand is moving belongs to the figure that was there.
    if (by === "agent") stage?.letGo()
  }, [facts.figure])
  const drafts = useDrafts(facts, forgive, fail)
  const model = modelInUse(facts)
  const last = useRef({ model: model?.id, colours: facts.colours })
  const isNewer = (facts.colours && isCounted(facts.colours)) || !working || last.current.model !== model?.id
  if (isNewer) last.current = { model: model?.id, colours: facts.colours }
  const spots = useSpot(facts, scene, step === "colours" && !isAtModel, fail)
  const addFiles = async (files: File[]) => {
    forgive()
    setSending(true)
    await takeIn(files, (paths) => attempt("add_files", { files: paths }), setFiles)
      .catch((error: unknown) => fail(error, "add_files"))
      .finally(() => setSending(false))
  }
  const stop = () => {
    // The person's own change goes on if it only waited for the agent.
    isStopped.current = !working?.isNext
    if (working?.work) void run("cancel", { work: working.work }).catch(fail)
  }
  const stopColouring = () => {
    // If an agent has asked for the same colours, they would only go on for that.
    for (const { work } of beside) void run("cancel", { work }).catch(fail)
  }

  const show: Bench["show"] = (view, photo) => {
    clear()
    setChoice(null)
    setShown(null)
    setTurningUp(false)
    // As soon as the 3D model comes, the figure is what counts.
    if (!isAtModel) setView(view)
    if (photo) setPhoto(photo)
  }
  const choose: Bench["choose"] = (chosen) => {
    clear()
    forgetPlace()
    setShown(null)
    setChoice((before) => chosen && { chosen, plan: planOf(chosen, facts, before?.plan ?? null), figure })
  }
  /** What was chosen on a figure that is gone. The next one has other problems and differences. */
  const { chosen, plan } = choice && isThere(choice.chosen, facts) ? choice : { chosen: null, plan: null }

  const isMine = running > 0 && by === "person"
  useEffect(() => {
    // One's own repair is done as soon as the figure is there, while the comparison goes on. If somebody else has changed
    // it, the problem may be another one, but the place and the sizes stay.
    setChoice((choice) =>
      choice?.plan && !isMine
        ? { chosen: { place: choice.plan.at }, plan: { ...choice.plan, suggested: null }, figure }
        : null,
    )
  }, [figure])
  useMissingFigure(facts, isUpToDate && !working && !hasFailed(refused), isStopped, change)
  const [lastModel, lastPhotos] = [useRef(model?.id), useRef(facts.photos.length)]
  useLayoutEffect(() => {
    // The way to another 3D model is over, or a draft was finished beside it. The figure from it is what counts, and the
    // choice of the drafts doesn't flash up before.
    if (model && model.id !== lastModel.current && (isAtModel || model.draft !== null)) {
      setView("figure")
      if (isAtModel) go(addressOf(project), true)
    }
    lastModel.current = model?.id
  }, [model?.id])
  useEffect(() => {
    // A new photo is there to make the 3D model from it.
    if (isAtModel && facts.photos.length > lastPhotos.current) setPhoto(facts.photos.at(-1)?.id)
    lastPhotos.current = facts.photos.length
  }, [facts.photos.length])
  useEffect(() => {
    if (target && stage && scene && fly(target, facts, scene, stage)) setTarget(null)
  }, [target, facts, scene, stage])
  useEffect(() => {
    // The way back in the browser leads here, too, and so does the address.
    if (step === "base") setTarget((target) => target ?? { part })
  }, [step])

  const goTo = async (to: Step, open?: { part: Part; figure?: string | null }) => {
    if (to !== step && beforeLeaving.current && !(await beforeLeaving.current())) return
    if (to !== step) {
      clear()
      forgetPlace()
      setShown(null)
      // Neither a photo nor the raw model has a base, or colours that get printed.
      if ((to === "base" || to === "colours") && view !== "figure") show("figure")
      // After a close look at the head, both steps would be about something that nobody sees.
      if (to === "colours" || to === "export") setTarget("whole")
    }
    if (to === "base" && (to !== step || open)) {
      const next = open ?? { part: partInNeed(facts) ?? "name" }
      setPart(next.part)
      setTarget(next)
    }
    setTurningUp(false)
    go(addressOf(project, to))
  }

  return {
    facts,
    isUpToDate,
    step,
    isAtModel,
    goToDrafts: async () => {
      if (beforeLeaving.current && !(await beforeLeaving.current())) return
      clear()
      forgive()
      setChoice(null)
      setShown(null)
      setTurningUp(false)
      drafts.goToPhoto(false)
      go(addressOf(project, DRAFTS))
    },
    drafts,
    beforeLeaving,
    goTo: (step) => void goTo(step),
    part,
    openPart: (part, figure) => void goTo("base", { part, figure }),
    colours: last.current.colours,
    // The base or the name may be gone.
    piece: piecesOf(facts.recipe).includes(openedPiece) ? openedPiece : "figure",
    openPiece,
    spots,
    showResult: (result) => result?.figure && setTarget({ part, figure: result.figure }),
    trial,
    tryOut,
    settle,
    takeBack,
    view,
    show,
    scene,
    isLoading,
    stage,
    setStage,
    chosen,
    choose,
    open: (chosen) => {
      if ("photo" in chosen) show("photo", chosen.photo)
      else if (view !== "figure") show("figure")
      choose(chosen)
      setTarget(chosen)
    },
    lookAt: (place) => {
      show("figure")
      setTarget({ place })
    },
    plan,
    adjust: (change) => {
      forgetPlace()
      setChoice((choice) => (choice?.plan ? { ...choice, plan: { ...choice.plan, ...change } } : choice))
    },
    showChange: ({ changed }) => {
      if (model && isAtModel) go(addressOf(project))
      const { photo, places } = whereIs(changed)
      if (photo && facts.photos.some(({ id }) => id === photo)) return show("photo", photo)
      if (view !== "figure") show("figure")
      setShown({ places, figure })
      // Several places are seen best from far away.
      setTarget(places.length === 1 ? { place: places[0] } : "whole")
    },
    shown: shown && scene?.view === "figure" && scene.figure === shown.figure ? shown.places : [],
    working,
    colouring,
    stopColouring,
    refused,
    files,
    forgive,
    fail,
    change,
    exported,
    stop,
    left,
    leave: (what) => setLeft((left) => new Set(left).add(what)),
    painting,
    paint,
    isTurningUp,
    turnUp: (isTurning) => {
      clear()
      setTurningUp(isTurning)
      setView(isTurning ? "raw" : "figure")
    },
    addFiles,
    chooseFiles: () => chooseFiles(addFiles),
    chooseModel: () => chooseFiles(addFiles, MODELS),
  }
}

/** Where to fly. */
type Target = Chosen | { part: Part; figure?: string | null } | "whole"

interface Choice {
  chosen: Chosen
  plan: Plan | null
  /** The figure on which it was chosen. */
  figure: string | null
}

function planOf(chosen: Chosen, facts: ProjectFacts, before: Plan | null): Plan | null {
  if ("problem" in chosen) return planFor(chosen.problem, facts)
  return "place" in chosen ? planAt(chosen.place, facts, before) : null
}

function isThere(chosen: Chosen, facts: ProjectFacts): boolean {
  if ("problem" in chosen) return !!facts.print_check?.problems.some(({ id }) => id === chosen.problem)
  return "place" in chosen || chosen.difference in differencesIn(facts, chosen.photo)
}

/** Returns false as long as the stage shows something else. */
function fly(target: Target, facts: ProjectFacts, scene: Scene, stage: Stage): boolean {
  if (typeof target === "object" && "photo" in target) {
    if (scene.view !== "photo" || scene.photo.id !== target.photo) return false
    const place = differencesIn(facts, target.photo).at(target.difference)
    if (place) stage.lookAtPhoto(place.in_photo_px, Math.max(2 * place.size_mm, facts.recipe.height_mm / 6))
    return true
  }
  if (scene.view !== "figure") return false
  if (target === "whole") {
    stage.look()
    return true
  }
  if ("part" in target) {
    if (target.figure && target.figure !== scene.figure) return false
    if (scene.standing) showPart(target.part, scene.standing, stage)
    return true
  }
  const at = "place" in target ? target.place : facts.print_check?.problems.find(({ id }) => id === target.problem)?.at
  if (at) stage.lookAt(at)
  return true
}

/** The engine has tried and refused. */
export const hasFailed = (refused: Refused | null) => !!refused && refused.why.refusal !== "cut_off"

/** They leave a figure as it is. */
const WITHOUT_CHANGE: WorkNow["operation"][] = [
  "create_project",
  "check_print",
  "compare_with_photos",
  "look",
  "set_colours",
  "export",
  "delete_project",
]

/** They take minutes, and the page shows what has come of them. */
const LONG: WorkNow["operation"][] = ["make_drafts", "finish_draft", "set_colours"]

function workingNow(works: WorkNow[], isSending: boolean, running: number): Working | null {
  // Whatever waits for other work isn't the interesting one.
  const work = works.find(({ doing }) => doing !== "waiting") ?? works[0]
  if (work) {
    const { doing, by, operation, progress } = work
    const agent = by.kind === "agent" ? by.name : null
    return {
      work: work.work,
      doing: doing!,
      progress,
      agent,
      // While the photos are compared, the new figure is there already.
      isChange: !WITHOUT_CHANGE.includes(operation) && doing !== "comparing",
      isNext: !!agent && running > 0,
    }
  }
  if (isSending) return { doing: "sending", progress: null, agent: null, isChange: false }
  return running > 0 ? { doing: "starting", progress: null, agent: null, isChange: false } : null
}

/**
 * Makes a figure that nobody has made yet, for example after an update of the program. It tries only once for each state,
 * and never after the person has stopped it.
 */
function useMissingFigure(
  facts: ProjectFacts,
  isIdle: boolean,
  isStopped: { current: boolean },
  change: Bench["change"],
) {
  const tried = useRef("")
  const { figure, photo_answer, history, colours } = facts
  const isUncounted = !!colours && !isCounted(colours)
  const isMissing = !!modelInUse(facts) && (!figure || isUncounted || photo_answer.answer === "not_compared")
  const state = `${figure} ${history.findLast(({ undone }) => !undone)?.id}`
  const { state: connection } = useLive()
  useEffect(() => {
    // Whatever was tried ended with the program.
    if (connection === "ended") tried.current = ""
  }, [connection])
  useEffect(() => {
    if (!isMissing || !isIdle || isStopped.current || tried.current === state || connection !== "on") return
    tried.current = state
    void change("check_print", {})
  }, [isMissing, isIdle, isStopped, state, connection, change])
}
