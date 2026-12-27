// Written by a test of the engine from its Rust types (crates/engine/src/tests/types.rs). Don't change it here: change the
// types there, then run `cargo test`.
//
// Lengths are mm on the finished figure, places are [x, y, z]: x to the viewer's right, y away from the viewer, z up from
// the floor. Times are texts like "2027-01-03T14:05:09.123Z". "None" in a comment is null here.

/** What a person types on another computer. */
export interface Access {
  /** For the browser, for example `http://192.168.1.20:8748`. It changes with the network. None while this computer isn't in one. */
  address: string | null
  /** It counts until a person switches the network off. */
  password: string
}

/** What a page has to know about the AI model before a person decides. */
export interface AiModel {
  /** The same for the colours from the photo. */
  colour_seconds: number | null
  /** The same for the further part that makes colours from photos. */
  colours_to_load_bytes: number
  /** How long this computer usually takes for one draft. None as long as it hasn't made any. */
  draft_seconds: number | null
  /** The same for the finished model. */
  finish_seconds: number | null
  /** This computer can make 3D models from photos. That needs a Mac with enough memory. */
  is_possible: boolean
  /** Address of Meta's licence for the part DINOv3. A person accepts it by loading the AI model. */
  licence: string
  /** So many bytes have to be loaded first. 0 as soon as the AI model is there. */
  to_load_bytes: number
  /** Whether the person wanted colours when they last finished a draft. */
  with_colours: boolean
}

/** Where a figure can get all its colours from. */
export type AllFrom =
  /** The raw model has colours. */
  | "model"
  /** The app has made the raw model from a photo, and can make colours for it. */
  | "photo"

/** What an operation answers. */
export interface Answer {
  /** The same facts for programs. */
  data: unknown
  /** True if the operation didn't do what was asked. `text` says why and what to do. */
  failed: boolean
  /** Pictures that help to judge the result. */
  pictures: Picture[]
  /** Sentences for a person or an agent. Says what happened, what was found, and what makes sense next. */
  text: string
  /** Id of work that hasn't finished yet, or of a request that waits for a person's click. */
  work: string | null
}

/** What is known about the figure of a project. */
export interface Answers {
  /** The colours of the print. None without a figure. */
  colours: ColoursFact | null
  /** Stands for this figure and no other. None if the figure as it is now hasn't been made yet. */
  figure: string | null
  /** The first of them makes sense next. Each of the others comes next if a person leaves everything before it as it is. */
  next: Next[]
  /** What happened on the way that a person should know. */
  notes: NoteFact[]
  /** What the figure shows other than the raw model. None without a figure. */
  on_purpose: OnPurpose | null
  /** Does it match the photo? */
  photo_answer: PhotoAnswer
  /** What the comparison with the photos has found. None if nobody has compared them yet or if there is nothing to compare. */
  photo_match: PhotoMatch | null
  /** Can it be printed? None without a figure. */
  print_check: PrintCheck | null
  /** Id of the project. */
  project: string
  /** Only in the answer to "repair". */
  repaired?: Repaired | null
  /** How the figure stands, and its base and name in numbers. None without a figure. */
  standing: StandingFact | null
}

/** Something that only a person may allow: to load the AI model, to export or, without either of them, to delete a project. */
export interface Asks {
  /** The figure as it was before the first of them. None if it isn't there any more, or if there never was one. */
  before: Before | null
  /** What agents have changed since the last export that the person made or allowed, as far as it still counts. The oldest change comes first. */
  changes: HistoryEntry[]
  /** For the files of an export. */
  folder: string | null
  /** How much of the AI model has to be loaded. */
  load_bytes: number | null
  /** The name of the project. */
  name: string
  open_in_slicer: boolean
  /** Whether the figure for an export passed its print check. */
  passed: boolean | null
  /** DINOv3 is among it. With their yes, a person accepts Meta's licence. */
  with_licence: boolean
}

/** What the figure stands on. */
export interface Base {
  /** Typeface of the name. */
  font: Font
  /** Thickness in mm. */
  height_mm: number
  /** Size from left to right in mm, for a round base its diameter. None: as large as the figure needs. */
  length_mm: number | null
  /** Height of a capital letter in mm. None: as large as looks right and has room. */
  letter_mm: number | null
  /** Distance between the feet and the rim in mm, for sizes that nobody has set. An oval comes closer to feet at the corners. */
  margin_mm: number
  /** How far it lies to the right and to the back of the place under the feet, in mm. */
  move_mm: [number, number]
  /** Name in raised letters. Empty for none. */
  name: string
  /** Middle of the name, to the right and to the back of the middle of the base, in mm. None: along the rim where it is read. */
  name_at_mm: [number, number] | null
  /** From where the name is read, in degrees: 0 from the front, 90 from the right, 180 from the back, -90 from the left. None: from the front, or from the right if that side is clearly longer. */
  name_turn: number | null
  /** How far the letters stand out in mm. None: as far as suits the print method. */
  relief_mm: number | null
  /** Outline of the base. */
  shape: BaseShape
  /** How deep the figure stands in the base, in mm. More hides a ragged underside. */
  sink_mm: number
  /** Size from front to back in mm. None: as large as the figure needs. A round base ignores it. */
  width_mm: number | null
}

/** What was different about the base. */
export interface BaseChange {
  font?: Font | null
  height_mm?: number | null
  /** None inside of this and the next ones means that the app sets it by itself again. */
  length_mm?: number | null
  letter_mm?: number | null
  margin_mm?: number | null
  move_mm?: [number, number] | null
  /** Empty if the name was taken off. */
  name?: string | null
  name_at_mm?: [number, number] | null
  name_turn?: number | null
  relief_mm?: number | null
  shape?: BaseShape | null
  sink_mm?: number | null
  width_mm?: number | null
}

/** The base as it is, whether somebody has set its size or the app. */
export interface BaseFact {
  /** From left to right. */
  length_mm: number
  /** Its middle, seen from above. */
  middle: [number, number]
  /** Its outline, seen from above, counter-clockwise. */
  rim: ([number, number])[]
  thickness_mm: number
  /** From front to back. */
  width_mm: number
}

/** Outline of the base. */
export type BaseShape =
  /** Follows the footprint. */
  | "oval"
  /** Circle. */
  | "round"
  /** Rectangle with rounded corners. */
  | "rectangle"
  /** The figure stands by itself. */
  | "none"

/** An earlier figure to compare with. */
export interface Before {
  /** Height of its base's upper side; 0 without a base. */
  base_top_mm: number
  /** Stands for this figure and no other. */
  figure: string
}

/** Who asks for an operation. */
export type Caller =
  /** The person, on the command line or in the browser. */
  | { kind: "person" }
  /** An AI agent. */
  | {
    kind: "agent"
    /** Name of the program it runs in, for example "Claude Code". */
    name: string
  }

/** A camera without lens faults that looks at the finished figure. In its own frame it looks along -z, with x to the right and y up. */
export interface CameraFact {
  /** Where the line of sight meets the photo, in pixels from its upper left corner. */
  center_px: [number, number]
  /** Distance of the picture plane, in pixels of the photo. */
  focal_px: number
  /** Turns places on the finished figure into places in the camera's frame: the three columns of the matrix, then the shift. */
  from_world: number[]
}

/** What was different afterwards. Everything that stayed the same is left out. */
export interface Changed {
  /** Parts that the app sets by itself again. What that has changed is told as well. */
  automatic?: Part[]
  base?: BaseChange | null
  colours?: ColoursChange | null
  cut_outs?: NewCutOut[]
  height_mm?: number | null
  level?: boolean | null
  method?: Method | null
  /** The model in use. */
  model?: string | null
  /** Photos that weren't in use before. */
  photos_added?: string[]
  photos_taken_out?: string[]
  /** Repairs, with their places on the figure as it is now. */
  repairs_added?: RepairFact[]
  repairs_taken_back?: RepairFact[]
  /** This was the beginning of the project. */
  started?: boolean | null
  tip_lengthwise?: number | null
  tip_sideways?: number | null
  turn?: number | null
  up?: Up | null
}

/** A colour in sRGB. Its text is "#rrggbb". */
export type Colour = string

/** The usual colours of filament. Every other colour is called after the nearest of them. */
export type ColourName =
  /** white */
  | "white"
  /** ivory */
  | "ivory"
  /** beige */
  | "beige"
  /** light grey */
  | "light_grey"
  /** grey */
  | "grey"
  /** black */
  | "black"
  /** brown */
  | "brown"
  /** dark brown */
  | "dark_brown"
  /** orange */
  | "orange"
  /** red */
  | "red"
  /** yellow */
  | "yellow"
  /** green */
  | "green"
  /** light blue */
  | "light_blue"
  /** blue */
  | "blue"
  /** purple */
  | "purple"
  /** pink */
  | "pink"

/** What a person has decided about the colours of a figure. Preset is one colour for everything, whichever is in the printer. */
export interface Colours {
  /** The colour of the base, or `None` for automatic: like the figure, the lightest of its filaments, or a light grey if it has all its colours. */
  base: Colour | null
  /** So many times as much light the figure has in full colour. `None` leaves it as it is, which is the tone of the photo for colours that come from one. */
  brightness?: number | null
  /** Where the colours of the figure come from. */
  figure: Source
  /** The filaments of the figure. `None` leaves them open: then the app suggests some. A figure in one colour has at most one. */
  filaments: Colour[] | null
  /** The same for the name: like the figure, the darkest of its filaments, or nearly black. */
  name: Colour | null
  /** The filaments that the person had when they last left the choice to the app. It suggests only these, so that a list that changes later doesn't change the figure. Empty means that they had not said it. */
  owned?: Colour[]
  /** Places that a person has coloured by hand. The later one counts. */
  places?: Place[]
}

/** What was different about the colours. */
export interface ColoursChange {
  /** None inside of this and the next one means that the app chooses the colour by itself again. */
  base?: NamedColour | null
  /** So many times as much light in full colour. */
  brightness?: number | null
  /** Where the colours of the figure come from. */
  figure?: Source | null
  /** The filaments of the figure. None inside of this one means that any one colour will do. */
  filaments?: NamedColour[] | null
  /** The app chooses the filaments of a figure in several of them, or it did so again. */
  filaments_by_app?: boolean | null
  /** The figure went to full colour, or no longer has it. That comes with another print method. */
  full?: boolean | null
  name?: NamedColour | null
  /** A place that got another colour by hand. */
  place?: PlaceFact | null
}

/** The filaments that the print needs, and what each of them is for. Or all colours of the figure. */
export interface ColoursFact {
  /** Where else than from one filament the figure can get its colours. None if there is nothing. */
  all_from: AllFrom | null
  /** None in full colour or without a base. The nearest one if the print has no room for the colour that was chosen. */
  base: number | null
  /** What the changes of the filament cost. None if there are none, or if nobody has counted them yet. */
  cost: Cost | null
  /** The numbers of the filaments for the figure. A single one, unless it has the colours of the photo or its 3D model. None in full colour. */
  figure: number[]
  /** In the order of their numbers: the first one is filament 1. None of them in full colour, or if the app hasn't chosen them yet. */
  filaments: FilamentFact[]
  /** What the photo tells about them. None if the figure doesn't have them, or if nobody has measured it yet. */
  from_photo: FromPhoto | null
  /** The figure has all colours of `chosen_colours.figure`. Only for a print service. */
  full: FullFact | null
  /** Stands for these colours of this figure and for no others. */
  id: string
  /** The browser gets them for the points of the fine surface, and not for those of the plain one. */
  is_fine: boolean
  /** The app has chosen those for the figure. */
  is_suggestion: boolean
  /** None in full colour or without a name. */
  name: number | null
  /** Places on the figure that somebody has coloured by hand. Full colour leaves whole areas out. */
  places: PlaceFact[]
  /** Those of `all_from` aren't there yet. To make them takes minutes. */
  to_make: boolean
  /** What a person has chosen for the figure, but no area of it gets. */
  unused: NamedColour[]
}

/** What it roughly costs to change the filament, on a printer with one nozzle that throws the rest away. */
export interface Cost {
  /** How often. From 100 on, tens. */
  changes: number
  /** How much more filament it needs, in steps of 10 g. Left out below an hour, where it is little. */
  grams?: number | null
  /** How much longer the print takes, in minutes: steps of 5, or whole hours from the first one on. */
  minutes: number
}

/** What helps against a problem. */
export type CureFact = RepairFact | PartFact

/** The part of a photo that belongs to the figure. */
export type CutOut =
  /** Numbers of the found subjects, counted from 1. Empty if none was found. */
  | { subjects: number[] }
  /** A picture in the folder `photos` whose transparency gives the shape. */
  | { file: string }

/** A place where the figure differs from the photo. */
export interface DifferenceFact {
  at: [number, number, number]
  /** Pixels of the photo from its upper left corner. */
  in_photo_px: [number, number]
  /** False for a guess: the cut-out may be wrong there. */
  is_sure: boolean
  kind: DifferenceKind
  size_mm: number
}

/** Which of the two has more. */
export type DifferenceKind =
  /** The photo shows something that the figure lacks. */
  | "missing"
  /** The figure has something that the photo doesn't show. */
  | "extra"

/** What work is busy with. */
export type Doing =
  | "starting" | "reading_photos" | "reading_model" | "standing" | "closing" | "repairing" | "surface" | "base" | "checking" | "comparing" | "drawing"
  /** Other work comes first: on the same project or, when 3D models are made from photos, on any. */
  | "waiting"
  /** Gives the figure all its colours. */
  | "colouring"
  /** Loads what is missing of the AI model for photos. */
  | "loading_ai_model"
  /** Makes drafts of a 3D model from a photo. */
  | "drafting"
  /** Makes the finished 3D model from a draft. */
  | "finishing"
  /** Makes colours for a 3D model from its photo. */
  | "making_colours"
  /** Changes, writes or deletes something. */
  | "saving"

/** A quick 3D model that shows what the finished one would be like. */
export interface DraftFact {
  /** Stands for this draft and no other. Names it for "finish_draft" and in the addresses of its picture and shape. */
  id: string
  /** How large the largest piece is that doesn't touch the body: its surface in percent of the body's. Measured. The figure leaves this piece out. If it is missing here, that doesn't mean that the draft is sound: extra or missing legs, tails, ears and jaws aren't noticed. */
  loose_percent?: number | null
  /** Id of the finished 3D model that was made from it. None if nobody has finished it yet. */
  model: string | null
  /** Counts the drafts of a photo with one outline. */
  number: number
  /** Id of the photo that it was made from. */
  photo: string
}

/** What "make_drafts" answers. */
export interface Drafts {
  drafts: DraftFact[]
  /** What makes sense next. */
  next: Next[]
  /** Id of the project. */
  project: string
}

/** Files that were written for printing. */
export interface Export {
  by: Caller
  /** Id of the last change before it. None if an earlier version of the app wrote the files. */
  change?: string | null
  /** A person agreed to it with a click. Not asked if a person exports, or if agents have full control. */
  confirmed: boolean
  /** Path of the 3MF file, or of the ZIP file for a print service. */
  file: string
  time: string
}

/** What "export" has written. */
export interface Exported {
  /** The colours of the print. None without a figure. */
  colours: ColoursFact | null
  /** Stands for this figure and no other. None if the figure as it is now hasn't been made yet. */
  figure: string | null
  /** The 3MF file, or the ZIP file for a print service that prints in colour, the STL file and the picture for approval. Their names say so if the figure didn't pass its check. */
  files: [string, string, string]
  /** The first of them makes sense next. Each of the others comes next if a person leaves everything before it as it is. */
  next: Next[]
  /** What happened on the way that a person should know. */
  notes: NoteFact[]
  /** What the figure shows other than the raw model. None without a figure. */
  on_purpose: OnPurpose | null
  /** The slicer that shows the figure now. */
  opened_in: string | null
  /** Does it match the photo? */
  photo_answer: PhotoAnswer
  /** What the comparison with the photos has found. None if nobody has compared them yet or if there is nothing to compare. */
  photo_match: PhotoMatch | null
  /** Can it be printed? None without a figure. */
  print_check: PrintCheck | null
  /** Id of the project. */
  project: string
  /** Only in the answer to "repair". */
  repaired?: Repaired | null
  /** How the figure stands, and its base and name in numbers. None without a figure. */
  standing: StandingFact | null
}

/** One filament of a print. */
export interface FilamentFact {
  /** None if any colour will do. */
  colour: NamedColour | null
  /** How much of the figure it gets, from 0 to 1. Base and name don't count. None if nobody has counted it yet. */
  share: number | null
  /** How the app shows it: its colour, or a plain one if any will do. */
  shown: Colour
}

/** What is wrong. */
export type FindingKind =
  /** Feet end in the air that would stand if the app set the figure on its feet. */
  | {
    /** How many. */
    feet: number
    /** How far the highest of them is above the base in mm, or above the ground without one. */
    gap_mm: number
    problem: "foot_hangs"
  }
  /** The figure has legs, but the app didn't find a way to set it on them. */
  | { problem: "not_on_feet" }
  /** The figure stands beside the flat top of its base. */
  | {
    /** How many feet reach over the edge. 0 if it is the underside of the figure. */
    feet: number
    /** How far, in mm. */
    over_mm: number
    problem: "beside_base"
  }
  /** The name reaches beyond the flat top of the base. What is outside is cut off. */
  | {
    /** How far, in mm. */
    over_mm: number
    problem: "name_over_edge"
  }
  /** The figure stands on the name. */
  | { problem: "name_covered" }
  /** The centre of mass isn't far enough inside the footprint. */
  | {
    /** The figure falls over when it is tipped by this angle. Below 0, it can't stand at all. */
    degrees: number
    problem: "topples"
  }
  /** A space inside, without an opening wider than [`WIDEST_OPENING`]. */
  | {
    problem: "hidden_cavity"
    /** Volume in mm³. */
    volume_mm3: number
  }
  /** A leg too thin to carry the figure. */
  | {
    /** Diameter in mm. */
    diameter_mm: number
    /** Height above the base in mm. */
    height_mm: number
    problem: "thin_leg"
    /** Diameter it should have in mm. */
    wanted_mm: number
  }
  /** A part too thin to come out whole. */
  | {
    /** Longest side of the box around it, in mm. */
    length_mm: number
    problem: "thin_part"
    /** Volume in mm³. */
    volume_mm3: number
    /** Thickness it should have in mm. */
    wanted_mm: number
  }

/** Typefaces for the name on the base. All are free for commercial use (SIL Open Font License). */
export type Font =
  /** Handwriting. */
  | "script"
  /** Plain and even. */
  | "sans"
  /** Classic, with serifs. */
  | "serif"
  /** Soft and round. */
  | "round"

/** The lower end of a leg, or of something that looks like one. */
export interface FootFact {
  /** Its lowest place. */
  at: [number, number, number]
  /** How far it ends above the base, or above the ground without one. 0 if it stands. */
  gap_mm: number
  /** How much longer the app has made its leg so that it stands, or shorter if it is negative. */
  leg_mm: number
  /** How far it reaches beyond the flat top of the base. */
  over_mm: number
  state: FootState
}

/** What a foot does. */
export type FootState =
  /** The base holds it. */
  | "stands"
  /** It ends in the air, but it would stand if the app set the figure on its feet. */
  | "hangs"
  /** It ends in the air however the figure stands. It is probably meant like that: a raised paw, or a tail. */
  | "raised"

/** What a photo tells about colours that come from it. */
export interface FromPhoto {
  /** From where it does, as a direction of length 1 on the finished figure. None together with `shows`. */
  from: [number, number, number] | null
  /** The app has compared the colours of the raw model with the side that the photo shows, and matched all of them to it. False if it didn't find that side: then they are those of the AI model. */
  is_matched: boolean
  /** Id of the photo. */
  photo: string
  /** How much of the figure it shows, from 0 to 1. All other colours are a guess. None if the comparison didn't find the side that the photo shows, so that all of them are one. */
  shows: number | null
}

/** The single colours beside a figure in full colour. */
export interface FullFact {
  /** None without a base. */
  base: NamedColour | null
  /** None without a name. */
  name: NamedColour | null
}

/** How much the figure lacks, or has more than the photo shows. */
export interface Gap {
  kind: DifferenceKind
  size_mm: number
}

/** A step of the history. */
export interface HistoryEntry {
  by: Caller
  changed: Changed
  /** Whether a 3D model was in use afterwards. Without one there is no figure to go back to. */
  has_model: boolean
  /** Names the change for "undo". */
  id: string
  time: string
  /** It was taken back and can be brought back. */
  undone: boolean
  /** What was done, in a sentence. */
  what: string
}

/** How the figure will be printed. */
export type Method =
  /** Home printer with a 0.4 mm nozzle. */
  | "filament-0.4"
  /** Home printer with a 0.2 mm nozzle. */
  | "filament-0.2"
  /** Powder print from a print service, in all colours that set_colours gives the figure. */
  | "print-service"

export interface Model {
  /** Number of the draft that the app has made it from. `original` is the name of the photo then. */
  draft: number | null
  id: string
  in_use: boolean
  /** Name of the file it was copied from. */
  original: string
}

/** The name as it is, whether somebody has set its size and place or the app. */
export interface NameFact {
  /** Its middle, to the right and to the back of the middle of the base. */
  at_mm: [number, number]
  /** The corners of a box around it, seen from above. For whoever reads it: lower left, lower right, upper right, upper left. */
  corners: [[number, number], [number, number], [number, number], [number, number]]
  /** The figure stands on a part of it. */
  is_covered: boolean
  /** Length of the whole name. */
  length_mm: number
  /** Height of a capital letter. */
  letter_mm: number
  /** How far it reaches beyond the flat top of the base. That part is cut off. */
  over_mm: number
  /** How far it stands out. */
  relief_mm: number
  /** The smallest letters that can be printed. */
  smallest_letter_mm: number
  /** From where it is read, in degrees: 0 from the front, 90 from the right, 180 from the back, -90 from the left. */
  turn: number
}

/** A colour with what it is called. */
export interface NamedColour {
  colour: Colour
  /** The nearest of the usual colours. */
  name: ColourName
  /** 1, or more for a colour that comes after others with the same name. */
  number: number
}

/** A photo with another cut-out than before. */
export interface NewCutOut {
  /** What belongs to the figure since then. */
  cut_out: CutOut
  /** Id of the photo. */
  photo: string
}

/** Something that makes sense next. */
export type Next =
  /** The project has no 3D model yet, and there is no photo to make one from. */
  | { next: "add_model" }
  /** Make drafts of a 3D model from the photo. */
  | { next: "make_drafts" }
  /** Choose the best of the drafts and finish it. */
  | { next: "choose_draft" }
  /** The figure as it is now hasn't been made yet. */
  | { next: "make_figure" }
  /** Another side of the raw model is up in the photo. */
  | {
    next: "turn_up"
    /** The photo can also have been taken from straight above or below. Then the figure is right as it is. */
    only_if_from_side: boolean
    /** The value for `change_settings(up)`. */
    up: Up
  }
  /** The figure leans so far that the wrong side may be up. */
  | { next: "look_how_it_stands" }
  /** Let the app set a part by itself again, because it spoils the print as somebody has set it by hand. `repair(fix)` does it. */
  | { next: "fit"; part: Part }
  /** The outline differs from a photo for sure. */
  | { next: "look_at_differences" }
  /** The figure falls over. */
  | { next: "change_stand" }
  /** A place spoils the print, and the app has no repair for it. */
  | {
    next: "look_at"
    /** Id of the problem. */
    problem: string
  }
  /** Carry out everything that the print check suggests. */
  | {
    /** Look for legs, ears and tails that shouldn't be there first. The repair would only make them thicker. */
    count_first: boolean
    /** False if the figure passed its check with warnings. */
    must: boolean
    next: "fix"
  }
  /** Give a photo a cut-out, because no subject was found in it. */
  | {
    next: "give_cut_out"
    /** Id of the photo. */
    photo: string
  }
  /** The comparison didn't work, because the cut-out of a photo shows no subject. */
  | {
    next: "correct_cut_out"
    /** Id of the photo. */
    photo: string
  }
  /** Compare the figure with the photo. */
  | { next: "compare" }
  /** The figure fits well from no side the photo that its 3D model was made from. So this draft may have a fault. */
  | { next: "choose_another_draft" }
  /** The outline fits well from no side. */
  | { next: "check_cut_out" }
  /** The outline fits from several sides. */
  | { next: "add_photo" }
  /** Count legs, ears and tails, then export. */
  | { next: "count_and_export" }

/** Something that happened while making the figure. */
export type NoteFact =
  /** Loose parts of the raw model were left out. `at` and `length_mm` are those of the longest one, `in_model` is its place on the raw model, in the unit of that. */
  | { at: [number, number, number]; count: number; in_model: [number, number, number]; length_mm: number; note: "loose_parts" }
  /** The figure was tipped onto its feet. */
  | { degrees: number; note: "levelled" }
  /** It would have to be tipped so far that it was left as it is. The wrong side may be up. */
  | { degrees: number; note: "not_levelled" }
  /** This share of the surface, from 0 to 1, was missing in the raw model and is made up. `at` is in the largest part. */
  | { at: [number, number, number]; note: "made_up"; share: number }
  /** Hidden spaces were filled. */
  | { note: "filled_cavities"; volume_mm3: number }
  /** The strands of a shaggy coat were joined to thicker locks with so much material. */
  | { note: "joined_strands"; volume_mm3: number }
  /** Legs were made longer or shorter so that all feet stand. Each number is the most of all legs, 0 if none was. */
  | { longer_mm: number; note: "legs_fitted"; shorter_mm: number }
  /** A part ends in the air above the base however the figure stands, such as a raised paw or a tail. */
  | { above_mm: number; at: [number, number, number]; note: "raised_foot" }
  /** The repair with this number, counted from 1, took off a part. */
  | { length_mm: number; note: "took_off"; repair: number }
  /** The repair with this number, counted from 1, finds nothing to work on any more. */
  | { note: "repair_without_effect"; repair: number }

/** What an open page has to know at every moment. */
export interface Now {
  /** The AI model that makes 3D models from photos. */
  ai_model: AiModel
  /** If it is another number than before, projects or their results have changed. */
  changes: number
  /** Agents may export, delete and load the AI model without a person's click. */
  full_control: boolean
  /** The page is on another computer in the network. */
  is_remote: boolean
  /** What other computers in the network need. None while a person doesn't want them, and always on those computers. */
  network: Access | null
  /** Number for the next question. The answer to that comes as soon as there is another one. */
  seen: number
  /** Stands for this program. If it isn't the one that the page began with, the page has to load itself again. */
  version: string
  /** Everything that is running or waits for a click, the oldest first. */
  works: WorkNow[]
}

/** What the figure shows other than the raw model: how many repairs of each kind have worked, and how thick they went on. */
export interface OnPurpose {
  cut_flat: number
  /** Feet get a little thicker above the base, up to so much on each side. 0 without a base. */
  feet_up_to_mm: number
  holes_closed: number
  /** Legs were made up to so much longer or shorter, so that all feet stand. 0 if none was. */
  legs_up_to_mm: number
  smoothed: number
  taken_off: number
  thickened: number
  /** The most that one of these added, on each side. */
  thickened_up_to_mm: number
}

/** The parts of the way a figure stands that people can set by hand. */
export type Part =
  /** How the figure is tipped, and how deep it stands. */
  | "stand"
  /** Size and place of the base. */
  | "base"
  /** Size, direction and place of the name. */
  | "name"

/** No repair, but what cures a problem that somebody has caused by hand. It takes back only what causes it: for "stand" how the figure is tipped, for "base" its size and place, for "name" its size, direction and place. */
export type PartFact = {
  action: "fit"
  part: Part
}

/** Answer to "Does it match the photo?" in short. */
export type PhotoAnswer =
  /** There is no photo. */
  | { answer: "no_photo" }
  /** No subject was found in the photo, and nobody has given a cut-out. */
  | { answer: "no_subject" }
  /** Nobody has compared them yet. */
  | { answer: "not_compared" }
  /** The comparison didn't work. */
  | { answer: "failed" }
  /** It isn't clear from where the photo was taken, so it says nothing. */
  | { answer: "unclear" }
  /** Another side of the raw model is up in the photo. */
  | { answer: "other_side_up" }
  /** The outline differs for sure. This is the largest difference. */
  | { answer: "differs"; kind: DifferenceKind; size_mm: number }
  /** The outline matches to within so many mm. */
  | {
    answer: "matches"
    /** The largest place where it may differ all the same. That is a guess, because the cut-out is unsure there. */
    may_differ: Gap | null
    /** So many other photos say nothing, because it isn't clear from where they were taken. */
    unclear: number
    within_mm: number
  }

/** What one photo says about the figure. */
export interface PhotoFact {
  /** From where the photo was taken. None if that isn't clear. */
  camera: CameraFact | null
  /** Those that are sure come first, and the largest of them first. */
  differences: DifferenceFact[]
  /** The outline only fits a photo taken from straight above or below. */
  is_steep: boolean
  /** Differences up to this size can't be told from the error of the measurement. */
  measurement_error_mm: number
  /** Id of the photo. */
  photo: string
  /** The side of the raw model that is up in the photo. None if that isn't clear. */
  up: Up | null
  verdict: Verdict
}

export interface PhotoInUse {
  /** What belongs to the figure: some of the subjects, or a cut-out of its own. */
  cut_out: CutOut
  /** Focal length as if taken with a 35 mm film camera, in mm. */
  focal_35mm: number | null
  id: string
  /** Name of the file it was copied from. */
  original: string
  /** Width and height. */
  size_px: [number, number]
  /** What was found in it. */
  subjects: Subject[]
}

/** What the comparison with the photos has found, or in a sentence why it didn't work. */
export type PhotoMatch = {
  failed: string
  /** Id of the photo whose cut-out has to be corrected. */
  photo: string
} | {
  /** Photos from clearly different sides agree with the figure, so that its thickness is checked too. */
  depth_checked: boolean
  photos: PhotoFact[]
  /** How to turn the figure so that the side in the photo faces the viewer. None if it nearly does. */
  turn_to_front: TurnToFront | null
}

/** A picture with a name. */
export interface Picture {
  /** Path of the PNG file on this computer. */
  file: string
  /** What it shows, for example "from the front". */
  name: string
}

/** A place on the figure with a colour that a person has chosen. */
export interface Place {
  /** Relative to the height, like the spot of a repair, so that it stays where it is at any height. */
  at: Spot
  /** Its colour. */
  colour: Colour
  /** How large a round dot is across, relative to the height as well. `None` means the whole marking that lies there. */
  size?: number | null
}

/** A place on the figure with a colour that somebody has chosen. */
export interface PlaceFact {
  /** Where it is on the finished figure. None as long as that isn't made. */
  at: [number, number, number] | null
  colour: NamedColour
  /** The number of the filament that prints it. That is the nearest one if the print has no room for its colour. None in full colour, in the history, or as long as nobody has counted. */
  filament: number | null
  /** How large the dot is across. None means the whole marking that lies there. */
  size_mm: number | null
}

/** How the raw model is set upright. */
export interface Placement {
  /** Sets the figure on its feet: tips it, and makes legs a little longer or shorter if they need it. Otherwise it keeps the tilt of the raw model. */
  level: boolean
  /** Tips the figure further by hand, in degrees. Positive lowers the end that points right at turn 0. */
  tip_lengthwise: number
  /** The same to the side. Positive lowers the side that faces the viewer at turn 0. */
  tip_sideways: number
  /** Turns the figure on its base, in degrees counter-clockwise seen from above. 0 has the head to the right. */
  turn: number
  /** Direction in the file of the raw model that points up. */
  up: Up
}

/** Answer to "Can it be printed?". */
export interface PrintCheck {
  /** How far every thickness can be off. */
  accuracy_mm: number
  /** Height of the base's upper side; 0 without a base. */
  base_top_mm: number
  method: Method
  /** Nothing was found that spoils the print. Warnings may remain. */
  passed: boolean
  /** All problems, the worst first. */
  problems: Problem[]
  /** Length, depth and height. */
  size_with_base_mm: [number, number, number]
  thinnest_leg: ThinnestLeg | null
  volume_mm3: number
  /** How many of them are only warnings. */
  warnings: number
}

/** Something that the print check has found. Its lengths are in mm, volumes in mm³. */
export type Problem = {
  at: [number, number, number]
  /** Names the problem for "repair". Only for this figure: the next one has other ids. */
  id: string
  /** What "fix" would carry out: a repair that has been tried out, or letting the app set a part by itself again. */
  repair: CureFact | null
  severity: Severity
} & ({
  /** How many. */
  feet: number
  /** How far the highest of them is above the base in mm, or above the ground without one. */
  gap_mm: number
  problem: "foot_hangs"
} | {
  problem: "not_on_feet"
} | {
  /** How many feet reach over the edge. 0 if it is the underside of the figure. */
  feet: number
  /** How far, in mm. */
  over_mm: number
  problem: "beside_base"
} | {
  /** How far, in mm. */
  over_mm: number
  problem: "name_over_edge"
} | {
  problem: "name_covered"
} | {
  /** The figure falls over when it is tipped by this angle. Below 0, it can't stand at all. */
  degrees: number
  problem: "topples"
} | {
  problem: "hidden_cavity"
  /** Volume in mm³. */
  volume_mm3: number
} | {
  /** Diameter in mm. */
  diameter_mm: number
  /** Height above the base in mm. */
  height_mm: number
  problem: "thin_leg"
  /** Diameter it should have in mm. */
  wanted_mm: number
} | {
  /** Longest side of the box around it, in mm. */
  length_mm: number
  problem: "thin_part"
  /** Volume in mm³. */
  volume_mm3: number
  /** Thickness it should have in mm. */
  wanted_mm: number
})

/** How far work is that takes minutes. */
export interface Progress {
  /** Bytes of the AI model that are there, or steps of the work on this draft, 3D model or its colours. */
  done: number
  /** Number of the draft that is being made or finished. */
  draft: number | null
  /** Number of the last draft that this work makes. */
  last_draft: number | null
  /** How many there will be. */
  of: number
  /** Until all of it is done, as far as this computer has measured how long it takes. */
  seconds_left: number | null
}

/** Everything about a project. */
export interface ProjectFacts {
  can_redo: number
  /** Number of changes before the present state, also of those that aren't in `history`. */
  can_undo: number
  /** Whether the files of the last export show another figure than the present one, or other colours. None if nothing was exported, or if an earlier version of the app did it. */
  changed_since_export: boolean | null
  /** What a person has decided about the colours. */
  chosen_colours: Colours
  /** The colours of the print. None without a figure. */
  colours: ColoursFact | null
  created: string
  /** Drafts of a 3D model from one of the photos, to choose from. As long as "make_drafts" works, more appear here. */
  drafts: DraftFact[]
  /** The last exports, the latest at the end. */
  exports: Export[]
  /** Stands for this figure and no other. None if the figure as it is now hasn't been made yet. */
  figure: string | null
  /** The changes around the present state, the oldest first. */
  history: HistoryEntry[]
  models: Model[]
  name: string
  /** The first of them makes sense next. Each of the others comes next if a person leaves everything before it as it is. */
  next: Next[]
  /** What happened on the way that a person should know. */
  notes: NoteFact[]
  /** What the figure shows other than the raw model. None without a figure. */
  on_purpose: OnPurpose | null
  /** The filaments that the person has, whichever project it is. None if they have never said it. Only they can change it. */
  own_filaments: NamedColour[] | null
  /** Does it match the photo? */
  photo_answer: PhotoAnswer
  /** What the comparison with the photos has found. None if nobody has compared them yet or if there is nothing to compare. */
  photo_match: PhotoMatch | null
  /** The photos in use. */
  photos: PhotoInUse[]
  /** Can it be printed? None without a figure. */
  print_check: PrintCheck | null
  /** Id of the project. */
  project: string
  recipe: Settings
  /** Only in the answer to "repair". */
  repaired?: Repaired | null
  /** How the figure stands, and its base and name in numbers. None without a figure. */
  standing: StandingFact | null
  /** Id of the work that is making something for this project right now. */
  work: string | null
}

/** A project in short, or in a sentence why it can't be read. */
export type ProjectLine = {
  changed: string
  /** Number of drafts of a 3D model to choose from. */
  drafts: number
  has_model: boolean
  height_mm: number
  method: Method
  name: string
  /** Whether it can be printed. None as long as the figure as it is now hasn't been made. */
  passed: boolean | null
  photo_answer: PhotoAnswer
  /** Number of problems that spoil the print. */
  problems: number
  project: string
  /** How it is, in a sentence. */
  state: string
  warnings: number
} | {
  problem: string
  project: string
}

/** All projects, the last used first. */
export interface ProjectList {
  projects: ProjectLine[]
}

/** What "look" says about a raw model. */
export interface RawModel {
  /** Id of the model. */
  model: string
  /** Id of the project. */
  project: string
  triangles: number
}

/** What a program can know about a refusal: only what a page has to act on, and what people meet often. */
export type Refusal =
  /** The project has changed since somebody saw what this was about. */
  | { refusal: "changed" }
  /** The figure as it is now has no problem with this id. */
  | { refusal: "problem_gone" }
  /** The repair found nothing to work on. */
  | { refusal: "no_effect" }
  /** The name on the base can't be written so large that it can be printed. */
  | { refusal: "no_room_for_name" }
  /** Somebody has put the base where no foot stands on it. */
  | { refusal: "off_base" }
  /** No figure comes out of the model with these settings. */
  | { refusal: "no_figure" }
  /** A number lies outside of its range, which includes both ends. */
  | {
    from: number
    /** What the operation calls it, for example "height_mm". */
    name: string
    refusal: "out_of_range"
    to: number
  }
  /** A typeface lacks a letter of the name on the base. */
  | {
    /** The letter with its accents. */
    letter: string
    /** A typeface that has all letters of the name. */
    other_font: Font | null
    refusal: "letter_missing"
  }
  /** The figure would be too long to print, for example a snake. */
  | {
    /** The largest height that works. */
    highest_mm: number
    /** Its length at this height. */
    length_mm: number
    refusal: "too_long"
  }
  /** The file is neither a photo nor a 3D model that the app can read. */
  | {
    /** Its path as the operation was given it, or its name if it is still on its way from the browser. */
    file: string
    refusal: "unreadable"
  }
  /** No subject was found in the photo. */
  | { refusal: "no_subject" }
  /** The picture check says no. There is no switch for it, and it stores and reports nothing. */
  | { refusal: "photo_refused" }
  /** The AI model found no shape in the photo. */
  | { refusal: "no_shape" }
  /** Colours from the photo didn't work out. The figure is there without them. */
  | { refusal: "no_colours" }
  /** The disk has no room for the AI model. */
  | { free_bytes: number; needed_bytes: number; refusal: "no_space" }
  /** The AI model didn't arrive whole. The next try goes on where this one stopped. */
  | { refusal: "not_loaded" }
  /** This computer can't make 3D models from photos: it isn't a Mac, or it has too little memory. */
  | { refusal: "not_this_computer" }
  /** Somebody stopped the work, or it isn't needed any more. */
  | { refusal: "stopped" }
  /** There is no such project, or not any more. */
  | { refusal: "no_project" }
  /** The disk is full, or the folder can't be written to. */
  | { refusal: "cant_save" }
  /** Only the sentence says more. */
  | { refusal: "other" }

/** A repair with the names and units that the operation "repair" uses. The place is None as long as the figure hasn't been made, because only then it's known where the figure stands on its base. */
export type RepairFact =
  | { action: "remove"; at: [number, number, number] | null }
  /** `amount_mm` is how much thicker than the raw model it gets there on each side, not how much thicker than before. */
  | {
    action: "thicken"
    amount_mm: number
    at: [number, number, number] | null
    /** Only where the figure is thinner than this. Then amount_mm is the most that is added. */
    below_mm?: number | null
    radius_mm: number
  }
  | { action: "smooth"; at: [number, number, number] | null; radius_mm: number; strength: number }
  | { action: "close-hole"; at: [number, number, number] | null; radius_mm: number }
  | { action: "cut-flat"; amount_mm: number }

/** What "repair" has done. */
export interface Repaired {
  /** Number of repairs. */
  count: number
  /** How many of them only showed up when the others were done. */
  later: number
}

/** Everything a person has decided about the figure. */
export interface Settings {
  base: Base
  /** Height without the base. */
  height_mm: number
  method: Method
  placement: Placement
  repairs: RepairFact[]
}

/** How bad a problem is. */
export type Severity =
  /** The print will fail or fall apart. */
  | "fails"
  /** Look at it before printing. */
  | "warning"

/** Where the colours of a figure come from. */
export type Source =
  /** It has a single colour. */
  | "one"
  /** The raw model has colours, and the figure gets them. */
  | "model"
  /** The app has made colours for the raw model from the photo that this was made from. There can be several attempts, and this is the number of one. */
  | { photo: number }

/** A place on the figure, as parts of the figure's height: `z` 0 is the floor, 1 the top; `x` and `y` count from the middle of the figure before it is turned on its base. So a spot keeps its meaning when size, base or turn change. */
export interface Spot {
  /** Towards the head of an unturned figure. */
  x: number
  /** Away from the viewer. */
  y: number
  /** Up. */
  z: number
}

/** How the figure stands. All lengths and places on the finished figure. */
export interface StandingFact {
  /** None without a base. */
  base: BaseFact | null
  /** What isn't as the app sets it by itself. `set_base(automatic)` takes these parts. */
  by_hand: Part[]
  /** Legs and what looks like them, such as a tail that hangs low, the lowest first. */
  feet: FootFact[]
  /** It stands on something wide, such as the underside of a sitting figure, and not only on feet. */
  is_flat: boolean
  /** None without a name. */
  name: NameFact | null
  /** How far the app has tipped the raw model so that it stands, in degrees. What was tipped by hand isn't in it. */
  tipped_degrees: number
}

export interface Subject {
  /** Left, top, width and height. */
  box_px: [number, number, number, number]
  number: number
}

export interface ThinnestLeg {
  at: [number, number, number]
  diameter_mm: number
}

/** How to turn the figure so that the side in a photo faces the viewer, or the long side nearer to it if the figure is clearly longer than wide. */
export interface TurnToFront {
  /** From where it was taken, in degrees around the figure. */
  from: number
  /** Id of the photo. */
  photo: string
  /** The value for `change_settings(turn)`. Always a whole quarter: in between, the figure would stand askew on its base. */
  turn: number
}

/** What `data` holds in an answer that comes before the work is finished. "wait" gets the rest. */
export interface Unfinished {
  /** Address of the question that a person has to answer with a click. */
  confirm_at?: string | null
  /** Id of the project, as soon as that is known. */
  project: string | null
  /** What it is busy with, in words. */
  step?: string | null
  work: string
}

/** Direction in the file of a raw model. */
export type Up =
  /** As the model came. */
  | "z"
  /** The side seen from below. */
  | "-z"
  /** The side seen at 180 degrees, as in files of many 3D programs. */
  | "y"
  /** The side seen at 0 degrees. */
  | "-y"
  /** The side seen at 90 degrees. */
  | "x"
  /** The side seen at 270 degrees. */
  | "-x"

/** The answer in one word. */
export type Verdict =
  /** No difference seen from the camera's side that is sure. */
  | "matches"
  /** The figure differs for sure. */
  | "differs"
  /** Unclear: the outline fits from nowhere, or only roughly. The photo shows too little of the subject, the cut-out is wrong, or the figure has other proportions. */
  | "no_fit"
  /** Unclear: the outline fits about equally well from several places, and each leads to another answer. */
  | "several_places"

/** What a change would lead to. Everything is empty if nobody can tell: there is no figure yet, or more would change than how it stands. */
export interface WhatIf {
  /** What would be wrong with that. The rest of the print check isn't among it. */
  problems: FindingKind[]
  /** Why the change would be refused. */
  refusal: Refusal | null
  /** How the figure would stand, with its base and name. */
  standing: StandingFact | null
  /** Moves the figure as it is shown to where it would stand: three columns of a matrix that turns it, and then how far it moves in mm. Legs that get longer or shorter are left out. */
  way: number[] | null
}

/** Unfinished work, for the pages that show it. */
export interface WorkNow {
  /** What it waits for. */
  asks: Asks | null
  by: Caller
  /** `None` while it waits for a click. */
  doing: Doing | null
  /** It makes colours from the photo, which takes minutes. Everything else can be done with the project meanwhile. */
  is_beside: boolean
  operation: "list_projects" | "create_project" | "get_project" | "add_files" | "cut_out" | "make_drafts" | "finish_draft" | "change_settings" | "look" | "compare_with_photos" | "check_print" | "repair" | "set_base" | "set_colours" | "undo" | "export" | "delete_project" | "wait" | "cancel"
  /** Only while the AI model works or is being loaded. */
  progress: Progress | null
  project: string | null
  work: string
}

/** The usual colours of filament, in the order in which people see them. */
export const USUAL_COLOURS: Record<ColourName, Colour> = {
  white: "#F0EEE8",
  ivory: "#E9DCBC",
  beige: "#CFAE82",
  light_grey: "#B9BDC0",
  grey: "#83878B",
  black: "#262626",
  brown: "#8B5A34",
  dark_brown: "#4E3323",
  orange: "#E67A30",
  red: "#C0392B",
  yellow: "#F1C232",
  green: "#3F8A4A",
  light_blue: "#7FB6DE",
  blue: "#2F5FAE",
  purple: "#6B4AA0",
  pink: "#E08CAB",
}

/** The values that each operation takes. */
export interface Operations {
  /** Lists all projects, the last used first, each with its state in one line. */
  list_projects: Record<string, never>
  /** Starts a project for one figure. Give it photos of the subject, which is cut out of them automatically: make_drafts turns one of them into a 3D model, and the others are compared with it. Or give it a 3D model that you have (PLY, STL, OBJ, GLB or 3MF). Returns the id of the project, which other operations ask for. */
  create_project: {
    /** Absolute paths of photos and 3D models on this computer. */
    files?: string[]
    /** Height of the figure without its base, in mm. 70 if left out. */
    height_mm?: number
    /** How it will be printed. "filament-0.4" if left out: a home printer with a 0.4 mm nozzle. */
    method?: "filament-0.4" | "filament-0.2" | "print-service"
    /** Name of the project, for example "Luna". */
    name: string
  }
  /** Tells everything about a project. That is: files, settings, repairs, base, what was done last and by whom, and the answers to "Does it match the photo?" and "Can it be printed?" as far as they are known. Use it first when you come back to a project. */
  get_project: {
    /** Id of the project. */
    project: string
  }
  /** Adds photos or 3D models to a project. The newest model becomes the one in use. */
  add_files: {
    /** Absolute paths of photos and 3D models on this computer. */
    files: string[]
    /** Id of the project. */
    project: string
  }
  /** Corrects the cut-out of a photo. Pick which of the found subjects belong to the figure, or give a cut-out made elsewhere (PNG with transparency or in white on black, as large as the photo or with a longest side of 2048 pixels). Returns a picture of the result. */
  cut_out: {
    /** Absolute path of a cut-out made elsewhere. */
    file?: string
    /** Id of the photo, for example "photo-1". */
    photo: string
    /** Id of the project. */
    project: string
    /** Numbers of the subjects that belong to the figure, as listed by get_project. Just 0 takes a photo that shows something else out of the project. */
    subjects?: number[]
  }
  /** Makes 3 quick drafts of a 3D model from a photo with its cut-out, on this computer, and shows each from four sides. That takes minutes. Some drafts have a serious fault (14 of 81 in our trials): compare the pose with the photo, and count legs, ears and tails. Face and fur only come in the next step. Drafts that are there aren't made again. The first time, the app has to load its AI model (about 10 GB). When an agent asks for that, a person has to confirm it and the licence with a click first, unless they switched agents to full control. */
  make_drafts: {
    /** Makes 3 more, if none of those that are there fits. */
    more?: boolean
    /** Id of the photo to make them from. Only needed if there are several with a cut-out: name the one that shows all of the subject best. */
    photo?: string
    /** Id of the project. */
    project: string
  }
  /** Makes the finished 3D model from a draft, puts it to use and makes the figure from it, on demand with its colours. That takes minutes. Then look at it, compare it with the photo and check the print. */
  finish_draft: {
    /** Makes the colours from the photo right after it, like set_colours with figure "photo". That takes 1 to 3 minutes longer, and the first time, the app has to load 3.5 GB more. */
    colours?: boolean
    /** Id of the draft. Its number is enough as long as only one photo has a draft with it. */
    draft: string
    /** Id of the project. */
    project: string
  }
  /** Changes height, print method, the model in use and how the figure stands, or the name of the project. Values that are left out stay as they are. */
  change_settings: {
    /** Height of the figure without its base, in mm. */
    height_mm?: number
    /** True sets the figure on its feet: the app tips it and makes legs a few mm longer or shorter where they need it. That is how it starts, and this also takes back what was tipped by hand. False keeps the tilt of the raw model. */
    level?: boolean
    /** How it will be printed. */
    method?: "filament-0.4" | "filament-0.2" | "print-service"
    /** Id of the model to use, for example "model-1". */
    model?: string
    /** New name of the project. Its id stays, and undo doesn't bring the old name back. */
    name?: string
    /** Id of the project. */
    project: string
    /** Tips the figure by hand, on top of how the app sets it, in degrees from -45 to 45. Positive lowers the end that points right at turn 0, usually the head. Feet that hang in the air afterwards are told. */
    tip_lengthwise?: number
    /** The same to the side. Positive lowers the side that faces the viewer at turn 0. */
    tip_sideways?: number
    /** Turns the figure on its base, in degrees counter-clockwise seen from above. At 0 its higher end, usually the head, points to the viewer's right, at -90 towards the viewer. */
    turn?: number
    /** Side of the raw model that has to be up, for a figure that stands on its head or lies on its side. Look at the raw model to find it: from that side, you see the figure from above. */
    up?: "z" | "-z" | "y" | "-y" | "x" | "-x"
  }
  /** Shows the figure in pictures. You see it from four sides, from the directions you name, or one place close up. Look before you judge form, face or lettering: the checks measure, but they don't see. */
  look: {
    /** Looks closer at one place. */
    close_up?: { at: [number, number, number]; radius_mm: number }
    /** Directions to look from, in degrees around the figure: 0 is the viewer's side, 90 the one on its right, 180 the back. If left out, four sides from which legs, ears and tails hide each other as little as possible. */
    from?: number[]
    /** Id of the project. */
    project: string
    /** Shows the whole raw model in its own colours instead of the finished figure. */
    raw_model?: boolean
  }
  /** Answers "Does it match the photo?". Finds the camera's position, lays the photo over the figure and lists where the outlines clearly differ, in mm. One photo says nothing about depth, and a match doesn't prove a part right: other shapes can have the same outline. Judge by eye what no outline shows: details inside it, such as the face, and whether left and right are swapped. */
  compare_with_photos: {
    /** Id of the project. */
    project: string
  }
  /** Answers "Can it be printed?" for the chosen print method. Fails if the figure falls over, if a foot hangs in the air or stands beside the base, if the name reaches over the edge or under the figure, or if a leg or the whole figure is too thin to come out whole. Everything else is a warning, such as other thin parts or a hollow space inside. The limits are rules of thumb for each method, not measurements; a leg counts as thick as a round one with the same cross-section. Names every problem with an id, a place in mm and, where possible, a repair that helps, and marks them all in a picture. Other operations only count the warnings. */
  check_print: {
    /** Id of the project. */
    project: string
  }
  /** Repairs the figure. "fix" alone carries out everything that check_print suggests. Or work on one place: remove a thin part, thicken, smooth, close a hole, or cut the underside flat. Name the problem from check_print by its id, or a place in mm. Returns pictures from before and after, and the new print check. The ids of the problems are new, too. */
  repair: {
    /** What to do. */
    action: "fix" | "remove" | "thicken" | "smooth" | "close-hole" | "cut-flat"
    /** For "thicken": material to add on each side, in mm, on top of what was added there before. For "cut-flat": height of the cut above the lowest point of the figure, in mm. */
    amount_mm?: number
    /** Position [x, y, z] in mm, if no problem is named: x to the viewer's right, y away from the viewer, z up from the floor. */
    at?: [number, number, number]
    /** Id of the figure that this was chosen on, for programs. If the figure has changed since, nothing is done. */
    figure?: string
    /** Id of a problem from check_print: the repair works at its place. If left out, "fix" carries out every repair that check_print suggests. */
    problem?: string
    /** Id of the project. */
    project: string
    /** Reach around the position in mm. For "thicken", "smooth" and "close-hole". */
    radius_mm?: number
    /** For "smooth": from 0 (nothing) to 1 (strong). 0.5 if left out. */
    strength?: number
  }
  /** Sets the base, the raised name on it and how deep the figure stands in it. Size and place of both are automatic until you set them, and "automatic" brings that back. Values that are left out stay as they are. Returns pictures; read the name on them letter by letter. */
  set_base: {
    /** Parts that the app sets by itself again: "stand" for how the figure is tipped and how deep it stands, "base" for size, place and thickness of the base, "name" for size, direction, place and relief of the name. Other values in the same call count on top of that. */
    automatic?: ("stand" | "base" | "name")[]
    /** Typeface of the name. */
    font?: "script" | "sans" | "serif" | "round"
    /** Thickness of the base in mm. 4 at first. */
    height_mm?: number
    /** Length of the base from the viewer's left to right in mm, from 10 to 500. For a round base its diameter. If nobody has set it, the base is as large as the feet and the name need. */
    length_mm?: number
    /** Height of a capital letter in mm, up to 100. The smallest that can be printed depends on typeface and print method; get_project tells it. The base grows with the letters if nobody has set its size, and so it does for a long name. */
    letter_mm?: number
    /** Distance between the feet and the rim in mm, for sizes that nobody has set. 5 at first. An oval comes closer to feet at the corners. */
    margin_mm?: number
    /** How far the base lies [to the right, to the back] of its place under the feet, in mm. */
    move_mm?: [number, number]
    /** Name in raised letters, wide enough for the print method in every typeface. By itself it stands in front, or on the right if that side of the base is clearly longer. An empty text takes it off. */
    name?: string
    /** Middle of the name, [to the right, to the back] of the middle of the base, in mm. What reaches over the edge is cut off. */
    name_at_mm?: [number, number]
    /** Length of the whole name in mm, instead of the height of its letters. */
    name_length_mm?: number
    /** From where the name is read, in degrees: 0 from the front, 90 from the right, 180 from the back, -90 from the left. Without name_at_mm, the name goes to the nearest of the four edges by itself. That fits 0, 90, 180 and -90; any other direction needs a place with name_at_mm as well. */
    name_turn?: number
    /** Id of the project. */
    project: string
    /** How far the letters stand out in mm, from 0.4 to 3. 0.8 if nobody has set it, 1 for a print service. */
    relief_mm?: number
    /** Outline of the base. */
    shape?: "oval" | "round" | "rectangle" | "none"
    /** How deep the figure stands in the base, in mm. 1 at first. More hides a ragged underside. */
    sink_mm?: number
    /** Width of the base from front to back in mm, from 10 to 500. A round base ignores it. */
    width_mm?: number
  }
  /** Sets the colours of the figure, its base and its name. A base or name in a colour of its own costs a few minutes of printing, because the printer has to change the filament now and then; several filaments in the figure cost many hours. "photo" takes the colours from the photo that the 3D model was made from. That takes minutes, and the first time the app has to load 3.5 GB, which a person confirms with a click. Soft fur becomes patchy with few filaments; `full` prints all colours, at a print service. `at` corrects a place. The app matches the colours to the side that the photo shows, if it finds that side. Those on the other sides are a guess, and no shade is exact: say so. Values that are left out stay as they are. Returns pictures from four sides. Look at eyes, nose, paws and the back. */
  set_colours: {
    /** Corrects one place on a figure in the colours of its photo or 3D model: its position [x, y, z] in mm, as in the pictures. Together with `colour`, and without any other choice. */
    at?: [number, number, number]
    /** The colour of the base, or "automatic": like the figure, the lightest of its filaments, or a light grey if it has all its colours. */
    base?: string
    /** Makes a figure in all its colours darker or brighter, from 0.7 to 3 times the light. 1 leaves it as it is: the app has already matched colours from the photo to the side that the photo shows. Another value helps if the photo itself is too dark or too bright. */
    brightness?: number
    /** The colour of that place, by its name or as #rrggbb. */
    colour?: string
    /** "photo" gives the figure the colours of the photo that its 3D model was made from, and makes them if they aren't there yet. "model" takes those of a 3D model from a file, if it has any. "one" goes back to a single colour. */
    figure?: "one" | "photo" | "model"
    /** The filaments for the figure: white, ivory, beige, light grey, grey, black, brown, dark brown, orange, red, yellow, green, light blue, blue, purple, pink or #rrggbb. A figure in the colours of its photo or 3D model gets 1 to 4 of them, and an empty list lets the app choose up to 3. A figure in one colour gets one, and an empty list leaves it open. The whole print has at most 4 colours, base and name included. */
    filaments?: string[]
    /** How a figure in the colours of its photo or 3D model is printed. True: in full colour, by a print service; thin parts need more material there, and nothing is ordered. False: in a few filaments. That sets the print method as well: false takes the filament printer that was chosen before, and with figure="one", the method from before full colour. If left out, the method stays as it is. */
    full?: boolean
    /** The same for the name on the base: like the figure, the darkest of its filaments, or nearly black. */
    name?: string
    /** Makes new colours from the photo for the same shape, if those that are there don't fit. */
    other_try?: boolean
    /** Id of the project. */
    project: string
    /** Makes that a round dot, so many mm across, from 1 to 30: 1.5 for an eye. If left out, the whole marking that lies there gets the colour, such as a mane or a white foot. A print service only prints dots. */
    size_mm?: number
  }
  /** Takes back the last changes of a project, or brings them back with redo. Or makes everything as it was after an earlier change. */
  undo: {
    /** Id of an earlier change, as listed by get_project, for making everything as it was after it. This is a new change that can be undone, too. Takes no other values. */
    back_to?: string
    /** Id of the change that has to go first, as listed by get_project. If it isn't the next one any more, nothing is done. */
    change?: string
    /** Id of the project. */
    project: string
    /** Brings back changes that were undone. */
    redo?: boolean
    /** Number of changes. 1 if left out. */
    steps?: number
  }
  /** Writes the files for printing. These are 3MF and STL, with a picture for approval; the 3MF opens in the slicer if you want. For a figure in several colours and a print service, it is a ZIP in place of the 3MF. When an agent asks for it, a person has to confirm with a click first, unless they switched agents to full control. A figure that failed its print check can still be exported; its files are then marked "not passed". */
  export: {
    /** Id of its colours that are meant, for programs. If they have changed since, nothing is done. */
    colours?: string
    /** Id of the figure that is meant, for programs. If the figure has changed since, nothing is done. */
    figure?: string
    /** Absolute path of the folder for the files. The project's own "export" folder if left out. */
    folder?: string
    /** Language of the words in the picture for approval. */
    language?: "en" | "de"
    /** Opens the 3MF in the installed slicer afterwards. */
    open_in_slicer?: boolean
    /** Id of the project. */
    project: string
  }
  /** Deletes a project with all its files for good. When an agent asks for it, a person has to confirm with a click first, unless they switched agents to full control. */
  delete_project: {
    /** Id of the project. */
    project: string
  }
  /** Waits for unfinished work, or for a person's click. Answers after 45 seconds at the latest; call it again if the work isn't finished by then. */
  wait: {
    /** Id of the work, as given by the operation that started it. */
    work: string
  }
  /** Stops unfinished work, or takes back a request for a person's click. */
  cancel: {
    /** Id of the work, as given by the operation that started it. */
    work: string
  }
}

/** What `data` holds if an operation failed: why, and the project if the work got so far. */
export type Failure = Refusal & { project?: string }

/** What `data` holds in the answer to each operation, unless that failed or is `Unfinished`. */
export interface Facts {
  list_projects: ProjectList
  create_project: Answers
  get_project: ProjectFacts
  add_files: Answers
  cut_out: Answers
  make_drafts: Drafts
  finish_draft: Answers
  change_settings: Answers
  look: Answers | RawModel
  compare_with_photos: Answers
  check_print: Answers
  repair: Answers
  set_base: Answers
  set_colours: Answers
  undo: Answers
  export: Exported
  delete_project: { deleted: string }
  wait: unknown
  cancel: { stopped: boolean }
}
