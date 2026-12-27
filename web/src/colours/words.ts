import type { AiModel, ColoursFact, Cost, FromPhoto, NamedColour, ProjectFacts } from "@/engine"
import type { Texts } from "@/texts"
import { isSame } from "./palette"

/** What the figure can look like. Each look has its colours and its print method. */
export type Look = "one" | "few" | "full"

export function lookOf({ chosen_colours, recipe }: Pick<ProjectFacts, "chosen_colours" | "recipe">): Look {
  if (chosen_colours.figure === "one") return "one"
  return recipe.method === "print-service" ? "full" : "few"
}

/** "Brown", or "Brown 2" for another one that is brown, too. */
export const nameOf = ({ name, number }: NamedColour, { colours }: Texts) =>
  number > 1 ? `${colours.names[name]} ${number}` : colours.names[name]

/** The same within a sentence, where only German writes it large. */
export const nameWithin = (colour: NamedColour, t: Texts) =>
  t.language === "de" ? nameOf(colour, t) : nameOf(colour, t).toLowerCase()

/**
 * The filaments with their numbers: "1 any colour, 2 Black". A single one needs no number. In full colour, where the colours
 * come from. With shares, it says how much of the figure each filament gets. What only the base or the name has gets none of it.
 */
export function listWords({ filaments, full, all_from }: ColoursFact, t: Texts, withShares = false): string {
  if (full && all_from) {
    const { inFull, all } = t.colours
    const beside = [full.base && inFull.base(nameWithin(full.base, t)), full.name && inFull.name(nameWithin(full.name, t))]
    return [all[all_from], ...beside.filter((part) => part !== null)].join(", ")
  }
  const names = filaments.map(({ colour, share }) => {
    const name = colour ? nameOf(colour, t) : t.colours.any
    if (!withShares || !share) return name
    const percent = Math.round(100 * share) / 100
    // A corrected place can be so small.
    return `${name}\u00a0${percent > 0 ? t.percent(percent) : `<\u00a0${t.percent(0.01)}`}`
  })
  return names.length === 1 ? names[0] : names.map((name, i) => `${i + 1}\u00a0${name}`).join(", ")
}

/** The same in the few words that a closed step has room for. */
export function lineWords(colours: ColoursFact | null, t: Texts): string {
  const { line } = t.colours
  if (colours?.full) return line.full
  const [first, ...others] = colours?.filaments ?? []
  return others.length > 0 ? line.several(others.length + 1) : first?.colour ? nameOf(first.colour, t) : line.one
}

/** What is other in the print than somebody has chosen it. */
export function lackWords({ colours, chosen_colours }: Pick<ProjectFacts, "colours" | "chosen_colours">, t: Texts): string[] {
  if (!colours || colours.full) return []
  const { filaments, base, name, places, unused } = colours
  const chosen: [string | null, number | null][] = [
    [chosen_colours.base, base],
    [chosen_colours.name, name],
    ...places.map(({ colour, filament }): [string, number | null] => [colour.colour, filament]),
  ]
  const isElse = ([wanted, number]: (typeof chosen)[number]) => {
    const got = filaments[(number ?? 0) - 1]?.colour
    return !!wanted && !!got && !isSame(got.colour, wanted)
  }
  const names = unused.map((it) => nameOf(it, t)).join(", ")
  return [names !== "" && t.colours.unused(names), chosen.some(isElse) && t.colours.noRoom].filter((it) => it !== false)
}

/** What the changes of filament roughly cost. Whole hours from the first one on. */
export function costWords({ changes, minutes, grams }: Cost, { colours }: Texts): string {
  const time = minutes < 60 ? colours.minutes(minutes) : colours.hours(Math.round(minutes / 60))
  return colours.cost(changes, time, grams ? `${grams}\u00a0g` : null)
}

/** How much of the colours is a guess, measured on this figure. */
export const guessWords = ({ shows, is_matched }: FromPhoto, { colours: { fromPhoto }, percent }: Texts) =>
  shows === null ? fromPhoto.noSide(is_matched) : fromPhoto.shows(percent(shows), is_matched)

/** What has to be loaded for colours from the photo, and how long they take: as long as last time, if there was one. */
export function takesWords({ colours_to_load_bytes: bytes, colour_seconds: seconds }: AiModel, t: Texts, isLonger: boolean) {
  const { loads, takes } = t.colours.fromPhoto
  return bytes > 0 ? loads(t.gigabytes(bytes), isLonger) : takes(seconds === null ? null : t.minutes(seconds), isLonger)
}

/** Not so for a moment after a change: then nobody knows yet which filaments the print needs. */
export const isCounted = ({ filaments, full }: ColoursFact) => !!full || filaments.length > 0

/** Whether the print has more than one colour. */
export const isColourful = ({ filaments, full }: ColoursFact) => !!full || filaments.length > 1

/** Whether somebody has chosen any colour. Everything in any one colour is how every figure begins. */
export const isColoured = (colours: ColoursFact) => isColourful(colours) || !!colours.filaments[0]?.colour
