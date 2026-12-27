import { nameWithin } from "@/colours/words"
import type { Caller, Changed, ColoursChange, HistoryEntry, Part, ProjectFacts } from "@/engine"
import { lengthOf } from "@/repair/plan"
import type { Texts } from "@/texts"

export const whoIs = (by: Caller, t: Texts) => (by.kind === "agent" ? by.name : t.common.you)

type Told = Pick<HistoryEntry, "changed" | "what">

/** What a change did, in the language of the page and short enough for a button: "height 80 mm". */
export function changeWords(entry: Told, t: Texts): string {
  const all = [...parts(entry.changed, t)]
  return all.length <= 2 ? allWords(entry, t) : t.history.change.several(all[0], all.length - 1)
}

/** Everything that a change did. With the facts of the figure, it also says how long a removed part was. */
export function allWords({ changed, what }: Told, t: Texts, facts?: ProjectFacts): string {
  // An entry without any known change is written by a newer or older engine. Its sentence is better than nothing.
  return [...parts(changed, t, facts)].join(", ") || what
}

function* parts(changed: Changed, t: Texts, facts?: ProjectFacts): Generator<string> {
  const { change } = t.history
  if (changed.started) return yield change.started
  const photos = changed.photos_added?.length ?? 0
  const out = changed.photos_taken_out?.length ?? 0
  if (changed.model) yield change.model
  // Null means that none is in use any more.
  if (changed.model === null) yield change.modelOut
  if (photos > 0) yield change.addedPhotos(photos)
  if (out > 0) yield change.photosOut(out)
  if (changed.cut_outs?.length) yield change.cutOut
  if (changed.height_mm != null) yield change.height(t.mm(changed.height_mm))
  // One choice in step 4 sets the print method, too.
  const { full, figure } = changed.colours ?? {}
  const isFull = !!full && !!changed.method
  if (isFull) yield change.fullColour
  else if (full === false && figure !== "one") yield change.fewFilaments
  else if (changed.method) yield change.method(t.files.methods[changed.method])
  if (changed.up) yield change.up
  const automatic = changed.automatic ?? []
  if (changed.level === false) yield change.levelOff
  else if (automatic.includes("stand")) yield changed.level ? change.levelOn : change.automatic.stand
  else if (changed.level) yield change.levelOn
  else if (changed.tip_lengthwise != null || changed.tip_sideways != null) yield change.tipped
  if (changed.turn != null) yield change.turn(t.degrees(changed.turn))
  yield* repairs(changed, t, facts)
  yield* baseParts(changed, t)
  if (changed.colours) yield* colours(isFull ? { ...changed.colours, figure: undefined } : changed.colours, t)
}

function* repairs(changed: Changed, t: Texts, facts?: ProjectFacts): Generator<string> {
  const { repairs_added: added = [], repairs_taken_back: back = [] } = changed
  const { change } = t.history
  const [first] = added
  const length = first?.action === "remove" && facts ? lengthOf(first, facts) : null
  if (added.length === 1) {
    if (length !== null) yield change.removeLong(t.mm(length))
    else yield first.action === "cut-flat" ? change.cutOff(t.mm(first.amount_mm)) : change[first.action]
  }
  if (added.length > 1) {
    const isStronger = added.every(({ action }) => action === "thicken")
    yield (isStronger ? change.strengthened : change.repaired)(added.length)
  }
  if (back.length > 0) yield change.repairsBack(back.length)
}

function* baseParts({ base, automatic = [] }: Changed, t: Texts): Generator<string> {
  const { change } = t.history
  if (automatic.includes("base")) yield change.automatic.base
  if (automatic.includes("name")) yield change.automatic.name
  if (!base) return
  if (base.shape) yield change.shape(t.base.shapes[base.shape])
  if (base.name != null) yield base.name ? change.name(base.name) : change.nameOff
  if (base.font) yield change.font
  const { length_mm: length, width_mm: width } = base
  if (length != null && width != null) yield change.baseSize(t.number(length), t.mm(width))
  else if (length != null) yield change.baseLength(t.mm(length))
  else if (width != null) yield change.baseWidth(t.mm(width))
  // What has become automatic is told as that.
  const isByHand = (part: Part) => !automatic.includes(part)
  if (base.move_mm && isByHand("base")) yield change.baseMoved
  if (base.letter_mm != null) yield change.letters(t.mm(base.letter_mm))
  if (base.name_at_mm) yield change.nameMoved
  if (base.name_turn != null) yield change.nameTurned
  if (base.relief_mm != null) yield change.relief(t.mm(base.relief_mm))
  const isOtherSize = (base.height_mm != null || base.margin_mm != null) && isByHand("base")
  if (isOtherSize || (base.sink_mm != null && isByHand("stand"))) yield change.sizes
}

/** Null means that the app chooses the colour by itself again. */
function* colours({ figure, filaments, filaments_by_app, base, name, brightness, place }: ColoursChange, t: Texts): Generator<string> {
  const { change } = t.history
  // A certain colour says already that there is one.
  if (figure && !(figure === "one" && filaments)) {
    // The first attempt has the number 0.
    yield typeof figure === "string" ? change.from[figure] : figure.photo > 0 ? change.from.otherTry : change.from.photo
  }
  if (filaments === null) yield change.anyColour
  else if (filaments?.length === 1) yield change.colour(nameWithin(filaments[0], t))
  else if (filaments) yield change.filaments(filaments.map((it) => nameWithin(it, t)).join(", "))
  if (filaments_by_app) yield change.filamentsByApp
  if (base !== undefined) yield base ? change.baseColour(nameWithin(base, t)) : change.baseLikeFigure
  if (name !== undefined) yield name ? change.nameColour(nameWithin(name, t)) : change.nameLikeFigure
  if (brightness != null) yield change.brightness(t.percent(brightness))
  if (place) yield change.placeColour(nameWithin(place.colour, t))
}

export interface Line {
  entry: HistoryEntry
  /** How far it lies ahead of the present state: 0 for the latest change, more for those that were undone. */
  steps: number
}

/** The list of the history, the latest first. */
export function linesOf(history: HistoryEntry[]): Line[] {
  const now = history.findLastIndex(({ undone }) => !undone)
  return history.map((entry, i) => ({ entry, steps: i - now })).reverse()
}

/** What the operation "undo" gets to make everything as it was after a change. Whatever came later stays in the list. */
export const wayTo = ({ entry, steps }: Line, history: HistoryEntry[]) =>
  steps > 0 ? { change: history.find(({ undone }) => undone)!.id, redo: true, steps } : { back_to: entry.id }

/** The changes that "Undo" and "Redo" would take next. Neither leads to where there was no 3D model: nothing works there. */
export function around(history: HistoryEntry[]): { undo?: HistoryEntry; redo?: HistoryEntry } {
  const now = history.findLastIndex(({ undone }) => !undone)
  const [before, after] = [history[now - 1], history[now + 1]]
  return { undo: before?.has_model ? history[now] : undefined, redo: after?.has_model ? after : undefined }
}
