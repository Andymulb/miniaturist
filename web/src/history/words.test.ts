import { expect, test } from "vitest"

import type { Changed, RepairFact } from "@/engine"
import { english, entry, facts, german } from "@/testing"
import { allWords, around, changeWords, linesOf, wayTo } from "./words"

const both = (changed: Changed) => [english, german].map((t) => changeWords({ changed, what: "?" }, t))
const leg: RepairFact = { action: "thicken", amount_mm: 0.4, at: [0, 0, 10], radius_mm: 4 }

test("a change is said in the language of the page", () => {
  expect(both({ height_mm: 62.5 })).toEqual(["height 62.5\u00a0mm", "Höhe 62,5\u00a0mm"])
  expect(both({ base: { name: "Luna" } })).toEqual(["name “Luna”", "Name „Luna“"])
  expect(both({ base: { name: "" } })).toEqual(["took the name off", "Name entfernt"])
  expect(both({ turn: 0 })).toEqual(["turned to 0°", "auf 0° gedreht"])
  expect(both({ level: false })).toEqual(["kept its tilt", "Neigung behalten"])
  expect(both({ level: true, automatic: ["stand"] })).toEqual(["set it on its feet", "auf die Füße gestellt"])
  expect(both({ tip_lengthwise: 4, tip_sideways: -2 })).toEqual(["tipped it", "gekippt"])
  expect(both({ base: { length_mm: 120, width_mm: 50 } })).toEqual(["base 120 × 50\u00a0mm", "Sockel 120 × 50\u00a0mm"])
  expect(both({ automatic: ["base"], base: { length_mm: null, move_mm: [0, 0] } })[0]).toBe("base automatic again")
})

test("a colour is told by its name, and that a part has none of its own any more", () => {
  const [black, brown] = (["black", "dark_brown"] as const).map((name) => ({ colour: "#262626", name, number: 1 }))
  expect(both({ colours: { base: brown, name: black } })).toEqual([
    "base in dark brown, name in black",
    "Sockel in Dunkelbraun, Name in Schwarz",
  ])
  expect(both({ colours: { filaments: [black] } })).toEqual(["figure in black", "Figur in Schwarz"])
  expect(both({ colours: { filaments: [brown, black] } })).toEqual(["filaments: dark brown, black", "Filamente: Dunkelbraun, Schwarz"])
  expect(both({ colours: { filaments_by_app: true } })[0]).toBe("filaments chosen by the app")
  expect(both({ colours: { figure: "model" } })).toEqual(["colours from the 3D model", "Farben vom 3D-Modell"])
  expect(both({ colours: { figure: "one", filaments: [black] } })[0]).toBe("figure in black")
  const place = { at: null, size_mm: 1.5, colour: brown, filament: null }
  expect(both({ colours: { place } })).toEqual(["a place in dark brown", "Stelle in Dunkelbraun"])
  expect(both({ colours: { brightness: 1.5 } })).toEqual(["brightness 150\u00a0%", "Helligkeit 150\u00a0%"])
  expect(both({ colours: { filaments: null, name: null } })[0]).toBe("figure in any one colour, name like the figure")
})

test("files that came together stand side by side", () => {
  expect(both({ model: "model-1", photos_added: ["photo-1"] })[0]).toBe("new 3D model, added a photo")
  expect(both({ photos_added: ["photo-2", "photo-3"] })[1]).toBe("2 Fotos hinzugefügt")
})

test("a 3D model that was taken out is told, alone and with its photo", () => {
  expect(both({ model: null })).toEqual(["took the 3D model out", "3D-Modell herausgenommen"])
  expect(both({ model: null, photos_taken_out: ["photo-1"] })[0]).toBe("took the 3D model out, took a photo out")
})

test("repairs are counted", () => {
  expect(both({ repairs_added: [leg] })[1]).toBe("Stelle verdickt")
  expect(both({ repairs_added: [{ action: "cut-flat", amount_mm: 2 }] })[0]).toBe("cut 2\u00a0mm off the underside")
  expect(both({ repairs_added: [leg, leg] })).toEqual(["strengthened 2 places", "2 Stellen verstärkt"])
  expect(both({ repairs_added: [leg, { action: "cut-flat", amount_mm: 1 }] })[0]).toBe("repaired 2 places")
})

test("a removed part is told with its length, as long as the figure lacks it", () => {
  const tail: RepairFact = { action: "remove", at: [-30, 0, 40] }
  const one = { changed: { repairs_added: [tail] }, what: "?" }
  const { recipe } = facts()
  const having = (...repairs: RepairFact[]) =>
    facts({ recipe: { ...recipe, repairs }, notes: [{ note: "took_off", repair: 2, length_mm: 23 }] })
  expect(allWords(one, english, having(leg, tail))).toBe("removed a part 23\u00a0mm long")
  expect(allWords(one, german, having(leg, tail))).toBe("Teil von 23\u00a0mm Länge entfernt")
  expect(allWords(one, english, having(leg))).toBe("removed a part")
})

test("many changes at once stay short, and unknown ones keep the sentence of the engine", () => {
  expect(both({ height_mm: 80, turn: 90, method: "print-service" })[0]).toBe("height 80\u00a0mm and 2 more")
  expect(both({})[0]).toBe("?")
  const many = { changed: { height_mm: 80, turn: 90, method: "print-service" }, what: "?" } as const
  expect(allWords(many, english)).toBe("height 80\u00a0mm, Print service, powder, turned to 90°")
})

test("full colour is one thing, though it sets colours and print method", () => {
  expect(both({ method: "print-service", colours: { figure: "model", full: true } })).toEqual(["full colour", "Vollfarbe"])
  expect(both({ method: "print-service", colours: { full: true } })[0]).toBe("full colour")
  expect(both({ colours: { figure: "model", full: true } })[0]).toBe("colours from the 3D model")
  expect(both({ method: "filament-0.4", colours: { full: false } })).toEqual(["a few filaments", "wenige Filamente"])
  expect(both({ method: "filament-0.4", colours: { figure: "one", full: false } })[0]).toMatch(/^Filament, .* nozzle, one colour$/)
  expect(both({ method: "print-service", colours: { figure: "one" } })[0]).toBe("Print service, powder, one colour")
})

test("undo and redo take the changes beside the present state", () => {
  const history = [entry("0", {}), entry("1", {}), entry("2", {}, { undone: true }), entry("3", {}, { undone: true })]
  const { undo, redo } = around(history)
  expect([undo?.id, redo?.id]).toEqual(["1", "2"])
  expect(around(history.slice(0, 1))).toEqual({ undo: undefined, redo: undefined })
})

test("undo ends at the first 3D model, also if it came after the photo", () => {
  const none = { has_model: false }
  const [started, photo, model] = [entry("0", {}, none), entry("1", {}, none), entry("2", {})]
  expect(around([started, photo, model]).undo).toBeUndefined()
  expect(around([started, photo, model, entry("3", {})]).undo?.id).toBe("3")
  // An agent has taken the model out in a new change, and that one is undone.
  expect(around([started, model, entry("3", {}, { ...none, undone: true })])).toEqual({})
})

test("the list begins with the latest and counts the way back to what was undone", () => {
  const history = [entry("0", {}), entry("1", {}), entry("2", {}, { undone: true }), entry("3", {}, { undone: true })]
  expect(linesOf(history).map(({ entry, steps }) => [entry.id, steps])).toEqual([
    ["3", 2],
    ["2", 1],
    ["1", 0],
    ["0", -1],
  ])
})

test("a way leads back to a change, or forward to one that was undone", () => {
  const history = [entry("0", {}), entry("1", {}), entry("2", {}, { undone: true }), entry("3", {}, { undone: true })]
  const [latest, , , first] = linesOf(history)
  expect(wayTo(latest, history)).toEqual({ change: "2", redo: true, steps: 2 })
  expect(wayTo(first, history)).toEqual({ back_to: "0" })
})
