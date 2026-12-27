import { isColourful } from "@/colours/words"
import type { Method, ProjectFacts } from "@/engine"
import { liveNow } from "@/live"
import type { Bench } from "@/project/bench"
import type { Texts } from "@/texts"

const KEPT = "slicer"

/**
 * Whether the 3MF file opens in the slicer after an export. A print service has its own programs, and somebody at
 * another computer wouldn't see it.
 */
export const opensSlicer = (method: Method) =>
  method !== "print-service" && !liveNow().isRemote && localStorage.getItem(KEPT) !== "off"
export const openSlicer = (isOn: boolean) => localStorage.setItem(KEPT, isOn ? "on" : "off")

/**
 * The figure that the person sees. An agent may have made another one a moment ago; then the engine refuses to export
 * this one, and the person gets to see the new one first.
 */
export const seenFigure = ({ facts, scene }: Pick<Bench, "facts" | "scene">): string | undefined =>
  (scene?.view === "figure" ? scene.figure : facts.figure) ?? undefined

/** The colours in which the person sees it. The same goes for them. */
const seenColours = ({ facts, scene }: Pick<Bench, "facts" | "scene">): string | undefined =>
  (scene?.view === "figure" ? scene.colours : facts.colours?.id) ?? undefined

/** What the operation "export" gets. The picture for approval only speaks English and German. */
export const exportOf = (bench: Pick<Bench, "facts" | "scene">, { language }: Pick<Texts, "language">) => ({
  figure: seenFigure(bench),
  colours: seenColours(bench),
  open_in_slicer: opensSlicer(bench.facts.recipe.method),
  language: language === "de" ? ("de" as const) : ("en" as const),
})

export type Kind = "3mf" | "zip" | "stl" | "png"

/** The files that an export writes. A print service that prints in colour gets a ZIP. */
export function kindsFor({ recipe, colours }: Pick<ProjectFacts, "recipe" | "colours">): Kind[] {
  const isZip = recipe.method === "print-service" && !!colours && isColourful(colours)
  return [isZip ? "zip" : "3mf", "stl", "png"]
}

/** The three files of an export. The engine only tells the path of the first one. */
export function filesOf(first: string) {
  const [, stem, kind] = first.match(/([^/]*)\.(3mf|zip)$/)!
  return ([kind, "stl", "png"] as Kind[]).map((kind) => ({ kind, name: `${stem}.${kind}` }))
}
