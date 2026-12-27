/** What agents do in the same project, and their questions. */
export const agents = {
  doing: (who: string, what: string) => `${who}: ${what}`,
  isWorking: (who: string) => `${who} is working on this figure`,
  isWorkingElsewhere: (who: string) => `${who} is working on another figure`,
  asksElsewhere: (who: string, name: string) => `${who} asks about “${name}”`,
  youAreNext: (who: string) => `First ${who}, then your change`,
  /** A value of a field. */
  overwritten: (who: string, value: string) => `${who} has just set this to “${value}”. With Return, yours counts.`,
  overwrittenSomehow: (value: string) => `This is “${value}” now. With Return, yours counts.`,
  exported: "exported the figure",
  // The question.
  asksExport: (who: string, name: string) => `${who} wants to export “${name}”`,
  asksDelete: (who: string, name: string) => `${who} wants to delete “${name}” for good`,
  asksLoad: (who: string) => `${who} wants to make a 3D model from the photo`,
  asksColours: (who: string) => `${who} wants to colour the figure`,
  filesGoHere: (first: string) => `${first}, STL and a picture go to the figure’s own folder.`,
  filesGoTo: (first: string, folder: string) => `${first}, STL and a picture go to ${folder}`,
  slicerOpens: "Then the slicer opens.",
  changes: "New changes by agents",
  noChanges: "None. Everything is your own, or you have already exported it.",
  no: "No",
  onlyClick: "Only a click counts here, no key.",
  overByYou: (who: string) => `${who} no longer asks, because you have changed the figure.`,
  over: (who: string) =>
    `${who} no longer asks: the figure has changed since, or the request was answered elsewhere or taken back.`,
}
