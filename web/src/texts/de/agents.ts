import type { agents as english } from "../en/agents"

export const agents: typeof english = {
  doing: (who, what) => `${who}: ${what}`,
  isWorking: (who) => `${who} arbeitet an dieser Figur`,
  isWorkingElsewhere: (who) => `${who} arbeitet an einer anderen Figur`,
  asksElsewhere: (who, name) => `${who} fragt wegen „${name}“`,
  youAreNext: (who) => `Erst ${who}, dann deine Änderung`,
  overwritten: (who, value) => `${who} hat hier gerade „${value}“ eingetragen. Mit Return gilt deine Eingabe.`,
  overwrittenSomehow: (value) => `Hier steht jetzt „${value}“. Mit Return gilt deine Eingabe.`,
  exported: "Figur exportiert",
  asksExport: (who, name) => `${who} möchte „${name}“ exportieren`,
  asksDelete: (who, name) => `${who} möchte „${name}“ endgültig löschen`,
  asksLoad: (who) => `${who} möchte aus dem Foto ein 3D-Modell machen`,
  asksColours: (who) => `${who} möchte die Figur färben`,
  filesGoHere: (first) => `${first}, STL und ein Bild kommen in den Ordner der Figur.`,
  filesGoTo: (first, folder) => `${first}, STL und ein Bild kommen nach ${folder}`,
  slicerOpens: "Danach öffnet sich der Slicer.",
  changes: "Neue Änderungen von Agenten",
  noChanges: "Keine. Alles ist von dir, oder du hast es schon exportiert.",
  no: "Nein",
  onlyClick: "Hier zählt nur ein Klick, keine Taste.",
  overByYou: (who) => `${who} fragt nicht mehr, weil du die Figur geändert hast.`,
  over: (who) =>
    `${who} fragt nicht mehr: Die Figur wurde seitdem geändert, oder die Anfrage wurde woanders beantwortet oder zurückgezogen.`,
}
