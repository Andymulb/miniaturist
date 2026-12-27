/** Step 4: the colours of the figure, its base and its name. */
export const colours = {
  title: "Colours",
  line: { one: "Any one colour", several: (colours: number) => `${colours} colours`, full: "Full colour" },
  what: "What gets the colour",
  parts: { figure: "Figure", base: "Base", name: "Name" },
  /** The ways to colour the figure, each with its print method. */
  look: "How the figure looks",
  looks: { one: "Any one colour", few: "A few filaments", full: "Full colour" },
  /** Of full colour. */
  service: "For a print service. Thin parts need more material there. Nothing is ordered.",
  /** Of a 3D model from elsewhere, without a photo. */
  noColours: "This 3D model has no colours of its own.",
  /** What the base and the name have as long as nobody chooses a colour for them. */
  likeFigure: "Like the figure",
  /** What else the figure can have. */
  all: { photo: "As in the photo", model: "As in the 3D model" },
  /** The colours that the app makes from the photo of a 3D model. */
  fromPhoto: {
    /** A switch beside the button that finishes a draft. `isLonger` in both sentences is true there. */
    withColours: "With colours",
    loads: (size: string, isLonger: boolean) =>
      `Loads ${size} once, then takes 1 to 3 minutes${isLonger ? " longer" : ""}.`,
    takes: (minutes: number | null, isLonger: boolean) =>
      `Takes ${!minutes ? "1 to 3 minutes" : minutes === 1 ? "about 1 minute" : `about ${minutes} minutes`}${isLonger ? " longer" : ""}.`,
    later: "You can also do it later.",
    /** With the size of what has to be loaded first. */
    make: (size: string | null) => `Colour it from the photo${size ? ` (${size})` : ""}`,
    otherTry: "Try other colours",
    shows: (share: string, isMatched: boolean) =>
      `The photo shows ${share} of the figure${isMatched ? ", and the colours there are matched to it" : ""}. The other colours are a guess, and no shade is exact.`,
    noSide: (isMatched: boolean) =>
      `The app couldn’t find the side that the photo shows. So all colours are a guess${isMatched ? "" : ", and they can be too dark"}.`,
    /** On the stage, while somebody looks at the other side. */
    notThis: "The photo doesn’t show this side. Its colours are a guess.",
    onlyHere: "For more colours, the 3D model has to be made here.",
  },
  /** Beside a figure with all its colours. */
  inFull: {
    automatic: "Automatic",
    base: (colour: string) => `base ${colour}`,
    name: (colour: string) => `name ${colour}`,
  },
  /** The same for a figure in several filaments. */
  inSeveral: { base: "Lightest filament", name: "Darkest filament" },
  /** What several filaments are chosen for. */
  filaments: "Filaments of the figure",
  limit: "At most 4 colours on one figure, base and name included. Take one out first.",
  /** What somebody has chosen, but the figure has nothing like it. */
  unused: (colours: string) => `Chosen, but no area gets it: ${colours}.`,
  noRoom: "The print has no room for one of the chosen colours. The nearest filament stands in for it.",
  /** Of a figure in full colour. */
  brightness: "Brightness",
  /** A place on the figure that gets another colour. */
  spot: {
    hint: "Wrong colour somewhere? Tap or click that place on the figure.",
    back: "Back to all colours",
    area: "This area",
    place: "This place",
    what: "What gets the colour there",
    whole: "Whole area",
    here: "Only here",
    size: "Size",
  },
  patchy: "Soft fur turns into patches with few filaments. In full colour it doesn’t.",
  anyFilament: "You choose the filament at the printer.",
  choose: "Or a certain colour",
  /** The number of a filament in the file. */
  inUse: (colour: string, filament: number) => `${colour}, filament ${filament}`,
  /** The filaments of a print: "1 any colour, 2 Black". */
  any: "any colour",
  cost: (changes: number, time: string, grams: string | null) =>
    `About ${changes === 1 ? "1 filament change" : `${changes} filament changes`}: roughly ${time}${grams ? ` and ${grams}` : ""} more.`,
  minutes: (minutes: number) => `${minutes} minutes`,
  hours: (hours: number) => (hours === 1 ? "1 hour" : `${hours} hours`),
  names: {
    white: "White",
    ivory: "Ivory",
    beige: "Beige",
    light_grey: "Light grey",
    grey: "Grey",
    black: "Black",
    brown: "Brown",
    dark_brown: "Dark brown",
    orange: "Orange",
    red: "Red",
    yellow: "Yellow",
    green: "Green",
    light_blue: "Light blue",
    blue: "Blue",
    purple: "Purple",
    pink: "Pink",
  },
  own: {
    title: "Which filaments do you have?",
    what: "From then on you only see these, for all figures. If you choose none, you see the usual colours.",
    other: "Another colour",
    done: "Done",
  },
  /** Step 5. */
  row: "Colours",
  /** While they are made from the photo. An export writes the ones from before. */
  notYet: "The new colours aren’t there yet.",
  slicerAsks: "Your slicer may ask which filament is which colour. This is the list.",
}
