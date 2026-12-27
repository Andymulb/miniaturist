import { useCallback, useEffect, useMemo, useState } from "react"

import { load } from "@/api"
import type { Before, ProjectFacts, StandingFact } from "@/engine"
import { modelInUse, type View } from "@/next"
import { differencesOf, firstPhoto, seenIn } from "@/photo/match"
import { lackOf, type Lack } from "@/photo/lack"
import { isColoured, isColourful, isCounted } from "@/colours/words"
import { cutOutLines, readGrey, readMesh, type Compared, type Dye, type Mesh, type PhotoView } from "@/stage"

/** What stands on the mat, all of it loaded. */
export type Scene =
  | FigureScene
  /** Without a mesh if nobody knows from where the photo was taken, or if there is no figure. */
  | { view: "photo"; mesh: Mesh | null; photo: PhotoView; lack: Lack | null }
  | { view: "raw"; mesh: Mesh }

export interface FigureScene {
  view: "figure"
  /** Id of the figure. */
  figure: string
  mesh: Mesh
  baseTop: number
  /** How this figure stands. */
  standing: StandingFact | null
  /** The figure before the last change, to show in red and blue what came off and what was added. */
  before: Compared | null
  /** Id of its colours. */
  colours: string | null
  /** Null as long as nobody has chosen any. */
  dye: Dye | null
  /** Nobody knows yet which filament each point gets. */
  isPale: boolean
}

/**
 * An earlier figure beside the present one. Null if a base came or went: the feet are made thicker for a base, and nobody
 * would know why the legs are red.
 */
const compared = (mesh: Mesh, baseTop: number, now: FigureScene): Compared | null =>
  baseTop > 0 === now.baseTop > 0 ? { mesh, baseTop, baseTopNow: now.baseTop } : null

/** Switching between views and undoing go back and forth between the same few. */
const KEPT_MESHES = 4
const meshes = new Map<string, Promise<Mesh | null>>()

function loadMesh(path: string): Promise<Mesh | null> {
  const mesh = meshes.get(path) ?? load(path).then(async (reply) => reply && readMesh(await reply.arrayBuffer()))
  // The latest one goes to the end, the oldest one goes.
  meshes.delete(path)
  meshes.set(path, mesh)
  mesh.catch(() => meshes.delete(path))
  for (const old of [...meshes.keys()].slice(0, -KEPT_MESHES)) meshes.delete(old)
  return mesh
}

/** The colours of the present figure. Which filament each point gets is only of interest if there are several. */
async function loadDye({ project, figure, colours }: ProjectFacts): Promise<Dye | null> {
  if (!colours || !isColoured(colours)) return null
  const { id, filaments, base, full, is_fine } = colours
  const reply = isColourful(colours) || is_fine ? await load(`${project}/figures/${figure}/colours/${id}`) : null
  const points = reply && new Uint8Array(await reply.arrayBuffer())
  if (full) return { colours: [], points, base: full.base?.colour ?? "#ffffff" }
  const shown = filaments.map(({ shown }) => shown)
  return { colours: shown, points, base: shown[(base ?? 1) - 1] }
}

/** The photo that somebody wants to see, or the one with the largest difference, and from where it was taken. */
function shownPhoto(facts: ProjectFacts, wanted: string | undefined) {
  const { photos, figure } = facts
  const byId = (wanted?: string) => photos.find(({ id }) => id === wanted)
  const photo = byId(wanted) ?? byId(differencesOf(facts)[0]?.photo) ?? firstPhoto(photos)
  return photo && { ...photo, camera: (figure && seenIn(facts, photo.id)?.camera) || null }
}

/** The shape of a draft, one unit high. Null if it isn't there any more. */
export const loadDraft = (project: string, draft: string) => loadMesh(`${project}/drafts/${draft}/model`)

/**
 * Loads what a view shows. Null if that isn't there (yet), for example while the figure is made. With `isAlone`, a photo comes
 * without the figure.
 */
async function loadScene(
  facts: ProjectFacts,
  view: View,
  photo: string | undefined,
  isAlone: boolean,
): Promise<Scene | null> {
  const { project, figure, print_check, standing } = facts
  if (view === "raw") {
    const model = modelInUse(facts)
    const mesh = model && (await loadMesh(`${project}/models/${model.id}`))
    return mesh ? { view, mesh } : null
  }
  if (view === "figure") {
    if (!figure) return null
    // Another colour only needs its few bytes: the shape is one of the kept meshes. A figure in several colours needs more points.
    const shape = facts.colours?.is_fine ? "fine" : "finished"
    const [mesh, dye] = await Promise.all([loadMesh(`${project}/figures/${figure}/${shape}`), loadDye(facts)])
    const baseTop = print_check?.base_top_mm ?? 0
    const colours = facts.colours?.id ?? null
    const isPale = !!facts.colours && !isCounted(facts.colours)
    return mesh && { view, figure, mesh, baseTop, standing, before: null, colours, dye, isPale }
  }
  if (!figure && !isAlone) return null
  const shown = shownPhoto(facts, photo)
  if (!shown) return null
  const { id, size_px, camera } = shown
  const [picture, cutOut, mesh] = await Promise.all([
    load(`${project}/photos/${id}`),
    load(`${project}/photos/${id}/cut-out`),
    !isAlone && camera && loadMesh(`${project}/figures/${figure}/subject`),
  ])
  if (!picture || !cutOut) return null
  const [width, height] = size_px
  const shape = await readGrey(await cutOut.blob())
  const lines = cutOutLines(shape, width)
  const url = URL.createObjectURL(await picture.blob())
  const shownView = { id, url, size: { width, height }, camera: mesh ? camera : null, lines }
  return { view, mesh: mesh || null, photo: shownView, lack: lackOf(shape, width) }
}

interface Shown {
  scene: Scene | null
  lastFigure: FigureScene | null
}

/** Until something new is there, the last scene stays: one can turn the figure while the next one is made. */
export function after({ scene, lastFigure }: Shown, view: View, next: Scene | null): Shown {
  const isEarly = next?.view === "figure" && next.isPale && !!lastFigure
  if (!next || isEarly) return { scene: view === "figure" ? lastFigure : scene?.view === view ? scene : null, lastFigure }
  if (next.view !== "figure") return { scene: next, lastFigure }
  const isNew = lastFigure && lastFigure.figure !== next.figure
  const before = isNew ? compared(lastFigure.mesh, lastFigure.baseTop, next) : null
  return { scene: { ...next, before }, lastFigure: next }
}

/** Loads what the view needs and shows it in one go, so that nothing flickers. */
export function useScene(
  facts: ProjectFacts,
  view: View,
  photo: string | undefined,
  isAlone: boolean,
  onError: (error: unknown) => void,
) {
  const [{ scene }, setShown] = useState<Shown>({ scene: null, lastFigure: null })
  const [isLoading, setLoading] = useState(true)
  const model = modelInUse(facts)?.id
  const sources = { figure: [facts.figure, facts.colours?.id, facts.colours?.filaments.length], raw: [model], photo: [facts.figure, isAlone, shownPhoto(facts, photo)] }
  const what = JSON.stringify([view, ...sources[view]])

  useEffect(() => {
    let isOver = false
    setLoading(true)
    loadScene(facts, view, photo, isAlone)
      .then((next) => {
        if (!isOver) setShown((shown) => after(shown, view, next))
        else if (next?.view === "photo") URL.revokeObjectURL(next.photo.url)
      })
      .catch((error: unknown) => isOver || onError(error))
      .finally(() => isOver || setLoading(false))
    return () => void (isOver = true)
    // `what` names everything that the scene is made from. The facts change more often.
  }, [what])
  useEffect(() => (scene?.view === "photo" ? () => URL.revokeObjectURL(scene.photo.url) : undefined), [scene])

  /** Takes red and blue away. */
  const clear = useCallback(
    () =>
      setShown((shown) => {
        const { scene } = shown
        return scene?.view === "figure" && scene.before ? { ...shown, scene: { ...scene, before: null } } : shown
      }),
    [],
  )
  // Without a model there is nothing that the last figure could still stand for.
  return { scene: model || scene?.view === "photo" ? scene : null, isLoading, clear }
}

/**
 * What the figure on the mat is compared with: the one before the last change or, while an agent asks the person to allow
 * an export, the one before all that the question names.
 */
export function useCompared(project: string, scene: Scene | null, asked: Before | null | undefined): Compared | null {
  const [earlier, setEarlier] = useState<{ figure: string; mesh: Mesh } | null>(null)
  const figure = asked?.figure
  useEffect(() => {
    if (!figure) return
    let isOver = false
    loadMesh(`${project}/figures/${figure}/finished`)
      .then((mesh) => isOver || setEarlier(mesh && { figure, mesh }))
      // Without it, there are no colours.
      .catch(() => {})
    return () => void (isOver = true)
  }, [project, figure])
  const baseTop = asked?.base_top_mm ?? 0
  return useMemo(() => {
    if (scene?.view !== "figure") return null
    return earlier && earlier.figure === figure ? compared(earlier.mesh, baseTop, scene) : scene.before
  }, [scene, earlier, figure, baseTop])
}
