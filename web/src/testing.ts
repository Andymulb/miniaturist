import type { HistoryEntry, PhotoFact, ProjectFacts } from "@/engine"
import type { Texts } from "@/texts"
import * as de from "@/texts/de"
import * as en from "@/texts/en"
import { formats } from "@/texts/formats"

/** All texts without a browser that says which language counts. */
export const english = { language: "en", ...en, ...formats("en-GB") } as unknown as Texts
export const german = { language: "de", ...de, ...formats("de-DE") } as unknown as Texts

/** A finished figure without any fault, for tests. */
export const facts = (change: Partial<ProjectFacts> = {}): ProjectFacts => ({
  can_redo: 0,
  can_undo: 1,
  changed_since_export: null,
  chosen_colours: { base: null, figure: "one", filaments: null, name: null },
  colours: {
    all_from: null,
    to_make: false,
    from_photo: null,
    base: 1,
    cost: null,
    figure: [1],
    full: null,
    is_fine: false,
    is_suggestion: false,
    filaments: [{ colour: null, share: 1, shown: "#B9BDC0" }],
    id: "c1",
    name: null,
    places: [],
    unused: [],
  },
  created: "2027-01-03T14:05:09Z",
  drafts: [],
  exports: [],
  figure: "f1",
  history: [
    entry("0", { started: true }, { has_model: false }),
    entry("1", { model: "model-1", photos_added: ["photo-1"] }),
  ],
  models: [{ draft: null, id: "model-1", in_use: true, original: "luna.ply" }],
  name: "Luna",
  next: [{ next: "count_and_export" }],
  notes: [],
  on_purpose: null,
  own_filaments: null,
  photo_answer: { answer: "matches", may_differ: null, unclear: 0, within_mm: 1.4 },
  photo_match: null,
  photos: [
    {
      cut_out: { subjects: [1] },
      focal_35mm: null,
      id: "photo-1",
      original: "luna.jpg",
      size_px: [800, 600],
      subjects: [{ box_px: [100, 100, 400, 400], number: 1 }],
    },
  ],
  print_check: {
    accuracy_mm: 0.2,
    base_top_mm: 4,
    method: "filament-0.4",
    passed: true,
    problems: [],
    size_with_base_mm: [80, 40, 74],
    thinnest_leg: null,
    volume_mm3: 30_000,
    warnings: 0,
  },
  project: "luna",
  standing: {
    base: { length_mm: 80, middle: [0, 0], rim: [], thickness_mm: 4, width_mm: 40 },
    by_hand: [],
    feet: [{ at: [20, 0, 3], gap_mm: 0, leg_mm: 0, over_mm: 0, state: "stands" }],
    is_flat: false,
    name: null,
    tipped_degrees: 0,
  },
  recipe: {
    base: {
      font: "script",
      height_mm: 4,
      length_mm: null,
      letter_mm: null,
      margin_mm: 5,
      move_mm: [0, 0],
      name: "",
      name_at_mm: null,
      name_turn: null,
      relief_mm: null,
      shape: "oval",
      sink_mm: 1,
      width_mm: null,
    },
    height_mm: 70,
    method: "filament-0.4",
    placement: { level: true, tip_lengthwise: 0, tip_sideways: 0, turn: 0, up: "z" },
    repairs: [],
  },
  work: null,
  ...change,
})

export const entry = (
  id: string,
  changed: HistoryEntry["changed"],
  change: Partial<HistoryEntry> = {},
): HistoryEntry => ({
  by: { kind: "person" },
  changed,
  has_model: true,
  id,
  time: "2027-01-03T14:05:09Z",
  undone: false,
  what: "did something",
  ...change,
})

/** The figure of `facts`, compared with photos. */
export function matching(...photos: Partial<PhotoFact>[]): ProjectFacts {
  const seen: PhotoFact = {
    camera: null,
    differences: [],
    is_steep: false,
    measurement_error_mm: 1.52,
    photo: "photo-1",
    up: null,
    verdict: "matches",
  }
  const all = photos.map((photo) => ({ ...seen, ...photo }))
  return facts({ photo_match: { depth_checked: false, photos: all, turn_to_front: null } })
}
