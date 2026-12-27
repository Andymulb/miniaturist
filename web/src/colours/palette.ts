import {
  USUAL_COLOURS,
  type Colour,
  type ColourName,
  type ColoursFact,
  type NamedColour,
  type PlaceFact,
  type ProjectFacts,
} from "@/engine"

/** What can have a colour of its own. */
export type Piece = "figure" | "base" | "name"

/** The 16 usual colours of filament. */
export const USUAL = Object.entries(USUAL_COLOURS).map(
  ([name, colour]): NamedColour => ({ colour, name: name as ColourName, number: 1 }),
)

/** The same colour, however it is written. */
export const isSame = (a: Colour, b: Colour) => a.toLowerCase() === b.toLowerCase()

/**
 * What one can choose from: the person's own filaments, or the usual colours. A print service has all of them. A figure keeps
 * the colours it has.
 */
export function paletteOf({
  own_filaments,
  colours,
  chosen_colours: { base, name },
  recipe,
}: Pick<ProjectFacts, "own_filaments" | "colours" | "chosen_colours" | "recipe">): NamedColour[] {
  const full = colours?.full
  const known = (recipe.method !== "print-service" && own_filaments) || USUAL
  const beside = [base && full?.base, name && full?.name]
  const used = full ? beside.flatMap((it) => it || []) : (colours?.filaments.flatMap(({ colour }) => colour ?? []) ?? [])
  return [...known, ...used.filter(({ colour }) => !known.some((it) => isSame(it.colour, colour)))]
}

/** No print has more colours, base and name included. */
const MOST = 4

/** The filaments that are chosen for the figure, also those that no area of it gets. A place by hand can have others. */
export function coloursOf(colours: ColoursFact | null): Colour[] {
  if (!colours) return []
  const own = colours.figure.flatMap((number) => colours.filaments[number - 1]?.colour?.colour ?? [])
  return [...own, ...colours.unused.map(({ colour }) => colour)]
}

/** The colours of the places by hand. `but` is one that doesn't count. */
export const coloursOfPlaces = (colours: ColoursFact | null, but?: PlaceFact | null): Colour[] =>
  colours?.places.filter((it) => it !== but).map(({ colour }) => colour.colour) ?? []

/**
 * Whether the print has room for a colour that a part gets now, or a place on the figure. What only this part has doesn't
 * count. `chosen` is what the figure has besides, and `but` a place that gives up its own.
 */
export function isRoomFor(
  colour: Colour,
  piece: Piece | "place",
  { colours, chosen_colours: { base, name } }: Pick<ProjectFacts, "colours" | "chosen_colours">,
  { chosen = piece === "figure" ? [] : coloursOf(colours), but }: { chosen?: Colour[]; but?: PlaceFact | null } = {},
) {
  if (!colours || colours.full) return true
  const others = [piece !== "base" && colours.base !== null && base, piece !== "name" && colours.name !== null && name]
  const used = [colour, ...chosen, ...coloursOfPlaces(colours, but), ...others.flatMap((it) => it || [])]
  return new Set(used.map((it) => it.toLowerCase())).size <= MOST
}

/** The parts of a figure that can have a colour. */
export function piecesOf({ base }: ProjectFacts["recipe"]): Piece[] {
  if (base.shape === "none") return ["figure"]
  return base.name ? ["figure", "base", "name"] : ["figure", "base"]
}

/** The colour that somebody has chosen for a part. Null if nobody has. */
export const chosenFor = (piece: Piece, { chosen_colours: { filaments, base, name } }: ProjectFacts): Colour | null =>
  ({ figure: filaments?.[0] ?? null, base, name })[piece]

/** Whether white is easier to read on it than black. */
export function isDark(colour: Colour): boolean {
  const [r, g, b] = [1, 3, 5].map((at) => (parseInt(colour.slice(at, at + 2), 16) / 255) ** 2.2)
  // At this brightness, both have the same contrast.
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.18
}
