/** Step 2, and the answer to "Can it be printed?". */
export const repair = {
  title: "Check and repair",
  toRepair: (places: number) => (places === 1 ? "1 place to repair" : `${places} places to repair`),
  nothingLeft: "Nothing left to repair",
  nothingWeakLeft: "Nothing left to strengthen",
  noFigure: "No figure yet",
  lying: "Is it lying on its side?",
  listComes: "The list appears when the figure is ready.",
  question: "Can it be printed?",
  passed: "Passed",
  notPassed: (problems: number) => `Not passed: ${problems === 1 ? "1 problem" : `${problems} problems`}`,
  warnings: (warnings: number) => (warnings === 1 ? "1 warning" : `${warnings} warnings`),
  thinnestLeg: (mm: string) => `Thinnest leg ${mm}`,
  notChecked: "Not checked yet",
  checking: "Checking …",

  // What the check has found, one line for each place or for several of a kind.
  leg: (mm: string) => `Leg ${mm}`,
  legJustUnder: (mm: string) => `Leg just under ${mm}`,
  thinPart: (mm: string) => `Thin part, ${mm} long`,
  // Several places of a kind in one line. `thick` is a size or "1.6 to 1.9 mm".
  legs: (legs: number, thick: string) => `${legs} legs, ${thick} thick`,
  range: (from: string, to: string) => `${from} to ${to}`,
  justUnder: (mm: string) => `just under ${mm}`,
  thinParts: (parts: number) => `${parts} thin parts`,
  cavities: (spaces: number) => `${spaces} hollow spaces`,
  footHangs: (feet: number, mm: string, isOnBase: boolean) => {
    const above = `${mm} above the ${isOnBase ? "base" : "ground"}`
    return feet === 1 ? `1 foot hangs ${above}` : `${feet} feet hang in the air, up to ${above}`
  },
  notOnFeet: "It doesn’t stand on its feet",
  notOnFeetHelp: "Tip it by hand, or take another draft or 3D model",
  besideBase: (feet: number, mm: string) =>
    `${feet === 0 ? "The figure reaches" : feet === 1 ? "1 foot reaches" : `${feet} feet reach`} ${mm} over the edge of the base`,
  nameOver: (mm: string) => `The name reaches ${mm} over the edge`,
  nameOverWhy: "That part is cut off",
  nameCovered: "The figure stands on the name",
  topples: (degrees: string) => `Falls over when tipped by ${degrees}`,
  topplesNow: "Falls over",
  cavity: (volume: string) => `Hollow space of ${volume}`,
  willBreak: "Will probably break",
  safer: (mm: string) => `${mm} would be safer`,
  thinnerThan: (mm: string) => `Thinner than ${mm}`,
  tooThin: (mm: string) => `Thinner than ${mm}, will probably break`,
  topplesWhy: "Too much weight on one side",
  cavityWhy: "Closed all around, so nothing gets out",
  /** At a ring on the figure, where no other words stand beside the number. */
  thick: (mm: string) => `${mm} thick`,
  long: (mm: string) => `${mm} long`,
  leftOut: (mm: string) => `left out, ${mm} long`,
  fallsOver: "falls over",
  hollow: "hollow",
  over: (mm: string) => `${mm} over the edge`,
  underFigure: "under the figure",
  measured: (accuracy: string) => `Measured to ±${accuracy}.`,
  rule: (limit: string) => `The ${limit} are a rule of thumb.`,
  rules: (leg: string, part: string) => `The ${leg} and the ${part} are rules of thumb.`,
  /** There is still something to look at. */
  byHand: "Something else wrong? Tap or click the figure.",

  goodToKnow: (notes: number) => `Good to know: ${notes}`,
  notes: {
    looseParts: (parts: number, mm: string) =>
      parts === 1
        ? `A loose part of the 3D model was left out. It was ${mm} long.`
        : `${parts} loose parts of the 3D model were left out, the longest ${mm} long.`,
    levelled: (degrees: string) => `The figure was tipped by ${degrees} so that it stands flat.`,
    notLevelled: (degrees: string) =>
      `To stand flat, the figure would have to be tipped by ${degrees}, so it was left as it is. Maybe the wrong side is up.`,
    madeUp: (percent: string) =>
      `At least ${percent} of the surface was missing in the 3D model. What you see there is a guess.`,
    madeUpHere: "a guess",
    filled: (volume: string) => `Hidden spaces of ${volume} were filled.`,
    strands: "Hair or fur is too thin to print strand by strand, so it was joined to thicker tufts.",
    onFeet: (degrees: string) => `The figure was tipped by ${degrees} so that it stands on its feet.`,
    /** 0 if no leg was changed that way. */
    legsFitted: (longer: string | 0, shorter: string | 0) =>
      `For that, legs were made ${[longer && `up to ${longer} longer`, shorter && `up to ${shorter} shorter`].filter(Boolean).join(" and ")}.`,
    raisedFoot: (mm: string, isOnBase: boolean) => {
      const ground = isOnBase ? "the base" : "the ground"
      return `A part ends ${mm} above ${ground}, such as a raised paw or a tail. If it should touch ${ground}, tip the figure.`
    },
    tookOff: (mm: string) => `A part ${mm} long was taken off.`,
    noEffect: (tool: string) => `One repair has no effect any more: “${tool}”.`,
    showRaw: "Show the 3D model",
  },

  // A place on the figure, and what can be done there.
  place: (mm: string) => `This place, ${mm} high`,
  backToList: "Back to the list",
  tool: "What to do",
  tools: {
    thicken: "Thicken",
    smooth: "Smooth",
    "close-hole": "Close a hole",
    remove: "Remove",
    "cut-flat": "Cut the underside flat",
  },
  toolWhat: {
    thicken: "Adds material here, less and less towards the rim.",
    smooth: "Evens out a rough place. Fine details go too.",
    "close-hole": "Click into the middle of the hole. It has to fit into the area. A wide dent stays.",
    remove: "Removes the thin part here and anything attached only to it. Click where it leaves the body.",
    "cut-flat": "Cuts off everything below the blue-green plane.",
  },
  onlyThin: (mm: string) => `Adds material only where it is thinner than ${mm}.`,
  reach: "Size of the area",
  amount: "Material on each side",
  strength: "Strength",
  cut: "How much comes off",
  doIt: {
    thicken: (mm: string) => `Thicken by ${mm}`,
    strengthen: "Strengthen here",
    smooth: "Smooth here",
    "close-hole": "Close the hole",
    remove: "Remove the part",
    "cut-flat": (mm: string) => `Cut off ${mm}`,
  },
  noMore: "The app can’t add more here than earlier repairs have.",
  done: {
    thicken: (mm: string) => `Thickened by ${mm} on each side`,
    thickenHere: "Thickened here",
    strengthen: (mm: string) => `Strengthened what was thinner than ${mm}`,
    notThicker: "Nothing got thicker, because an earlier repair adds as much here",
    smooth: "Smoothed",
    "close-hole": "Filled at this place",
    remove: (mm: string) => `Took off a part ${mm} long`,
    removed: "Took off a part",
    "cut-flat": (mm: string) => `Cut ${mm} off the underside`,
    several: (places: number) => `Strengthened ${places} places`,
    by: (who: string, done: string) => `${who}: ${done}`,
  },
}
