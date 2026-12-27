/** Why something didn't work, and what to do about it. */
export const failures = {
  changed: "The figure has just changed, so nothing was done. Look at it as it is now.",
  problem_gone: "This place has just changed. This is the new list.",
  noEffect: {
    "close-hole": "There is no hole here. Click into the hole, or make the area larger.",
    remove: "There is no part here that is thin enough to take off. Click where it leaves the body.",
    "cut-flat": "There is nothing below this height.",
    other: "There was nothing to do here.",
  },
  no_room_for_name:
    "The name doesn’t fit: even with the smallest letters that can be printed, its base would be too long. Take a shorter name or other letters.",
  off_base: "No foot stands on the base like that.",
  no_figure: "As it is now, no figure comes out of this 3D model.",
  outOfRange: (what: string, from: string, to: string) => `${what}: from ${from} to ${to} is possible.`,
  ranges: {
    brightness: "Brightness",
    size_mm: "Size",
    height_mm: "Height",
    turn: "Turn",
    margin_mm: "From the feet to the rim",
    sink_mm: "Depth in the base",
    tip_lengthwise: "Tip lengthwise",
    tip_sideways: "Tip sideways",
    length_mm: "Length",
    width_mm: "Width",
    move_mm: "Exact place",
    letter_mm: "Letter height",
    name_length_mm: "Length",
    name_turn: "Direction",
    name_at_mm: "Exact place",
    relief_mm: "Raised by",
    radius_mm: "Size of the area",
    amount_mm: "Amount",
    strength: "Strength",
  } as Record<string, string>,
  value: "This value",
  letterMissing: (letter: string) => `These letters have no “${letter}”. Choose others.`,
  letterNowhere: (letter: string) => `None of the letters has “${letter}”. Write the name without it.`,
  tooLong: (length: string, highest: string) =>
    `At this height the figure would be ${length} long. Up to ${highest} high is possible.`,
  no_subject: "No subject was found in the photo. Mark it yourself.",
  photo_refused:
    "The photo seems to show nudity. Miniaturist makes no 3D model from such photos. If that’s wrong, take another photo.",
  no_shape: "The app recognised no shape in the photo. Take another one that shows the subject whole and clearly.",
  no_colours: "The colours didn’t work out. The figure stays as it is.",
  noSpace: (needed: string, free: string) =>
    `There isn’t enough room for the AI model: it needs ${needed}, and ${free} are free. Make room on the disk, then try again.`,
  not_loaded:
    "The AI model didn’t arrive completely. Check the internet connection and try again: it goes on where it stopped.",
  not_this_computer:
    "To make 3D models from photos, Miniaturist has to run on a Mac with an Apple chip and at least 16 GB of memory. You can add a 3D model that was made elsewhere.",
  stopped: "This was stopped before it was finished.",
  no_project: "This figure doesn’t exist any more.",
  cant_save: "Nothing could be saved. Maybe the disk is full.",
  cut_off: "The connection to the app broke off. If your last change is missing, make it again.",
  /** `message` is a sentence of the engine, in English. */
  other: (message: string) => `The app says: ${message}`,
  // One line for each file.
  tooLarge: (file: string) => `${file} is larger than 1 GB.`,
  wrongFile: (file: string) => `${file} is neither a photo nor a 3D model that the app can read.`,
  kinds: "3D models: PLY, STL, OBJ, GLB, 3MF. Photos: JPEG, PNG, WebP, TIFF, HEIC.",
  damagedFile: (file: string) => `${file} is damaged or empty.`,
  notReadable: (file: string) => `${file} can’t be opened. Folders don’t work, only files.`,
}
