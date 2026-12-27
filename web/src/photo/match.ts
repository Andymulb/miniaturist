import type { DifferenceFact, PhotoFact, PhotoInUse, ProjectFacts } from "@/engine"

/** The photos that were compared with the figure. */
export const photosOf = ({ photo_match }: ProjectFacts) =>
  photo_match && "photos" in photo_match ? photo_match.photos : []

/** What the comparison says about a photo. */
export const seenIn = (facts: ProjectFacts, photo: string) => photosOf(facts).find((it) => it.photo === photo)

export const isOtherSideUp = ({ up }: PhotoFact, { recipe }: ProjectFacts) => !!up && up !== recipe.placement.up

/** Where a photo and the figure differ. As long as the figure lies on its side, that says nothing. */
export function differencesIn(facts: ProjectFacts, photo: string): DifferenceFact[] {
  const seen = seenIn(facts, photo)
  return seen && !isOtherSideUp(seen, facts) ? seen.differences : []
}

/** How to turn the figure if the photo shows another side of it than the one that faces the viewer. */
export const turnToFront = ({ photo_match }: ProjectFacts) =>
  photo_match && "turn_to_front" in photo_match ? photo_match.turn_to_front : null

export interface Spotted {
  photo: string
  /** Which one of the photo's differences it is. */
  index: number
  difference: DifferenceFact
}

/** The differences of all photos, the largest first. What several photos see at the same place counts once. */
export function differencesOf(facts: ProjectFacts): Spotted[] {
  const all = photosOf(facts).flatMap(({ photo }) =>
    differencesIn(facts, photo).map((difference, index) => ({ photo, index, difference })),
  )
  const rank = ({ difference: { is_sure, size_mm } }: Spotted) => (is_sure ? 1e6 : 0) + size_mm
  const kept: Spotted[] = []
  for (const one of all.toSorted((a, b) => rank(b) - rank(a))) {
    const isSame = ({ difference: { at, kind, size_mm } }: Spotted) =>
      kind === one.difference.kind && Math.hypot(...at.map((value, i) => value - one.difference.at[i])) < size_mm / 2
    if (!kept.some(isSame)) kept.push(one)
  }
  return kept
}

/** Whether anything in a photo belongs to the figure. */
export const hasCutOut = ({ cut_out }: PhotoInUse) => "file" in cut_out || cut_out.subjects.length > 0

/** The photo to begin with: the first one that shows a subject. */
export const firstPhoto = (photos: PhotoInUse[]): PhotoInUse | undefined => photos.find(hasCutOut) ?? photos[0]
