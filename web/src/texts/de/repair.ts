import type { repair as english } from "../en/repair"

export const repair: typeof english = {
  title: "Prüfen und reparieren",
  toRepair: (places) => (places === 1 ? "1 Stelle zu reparieren" : `${places} Stellen zu reparieren`),
  nothingLeft: "Nichts mehr zu reparieren",
  nothingWeakLeft: "Nichts mehr zu verstärken",
  noFigure: "Noch keine Figur",
  lying: "Liegt sie auf der Seite?",
  listComes: "Die Liste erscheint, sobald die Figur fertig ist.",
  question: "Lässt sie sich drucken?",
  passed: "Bestanden",
  notPassed: (problems) => `Nicht bestanden: ${problems === 1 ? "1 Problem" : `${problems} Probleme`}`,
  warnings: (warnings) => (warnings === 1 ? "1 Warnung" : `${warnings} Warnungen`),
  thinnestLeg: (mm) => `Dünnstes Bein ${mm}`,
  notChecked: "Noch nicht geprüft",
  checking: "Wird geprüft …",

  leg: (mm) => `Bein ${mm}`,
  legJustUnder: (mm) => `Bein knapp unter ${mm}`,
  thinPart: (mm) => `Dünnes Teil, ${mm} lang`,
  legs: (legs, thick) => `${legs} Beine, ${thick} dick`,
  range: (from, to) => `${from} bis ${to}`,
  justUnder: (mm) => `knapp unter ${mm}`,
  thinParts: (parts) => `${parts} dünne Teile`,
  cavities: (spaces) => `${spaces} Hohlräume`,
  footHangs: (feet, mm, isOnBase) => {
    const above = `${mm} über dem ${isOnBase ? "Sockel" : "Boden"}`
    return feet === 1 ? `1 Fuß hängt ${above}` : `${feet} Füße hängen in der Luft, bis zu ${above}`
  },
  notOnFeet: "Sie steht nicht auf ihren Füßen",
  notOnFeetHelp: "Kipp sie von Hand oder nimm einen anderen Entwurf oder ein anderes 3D-Modell",
  besideBase: (feet, mm) =>
    `${feet === 0 ? "Die Figur ragt" : feet === 1 ? "1 Fuß ragt" : `${feet} Füße ragen`} ${mm} über den Rand des Sockels`,
  nameOver: (mm) => `Der Name ragt ${mm} über den Rand`,
  nameOverWhy: "Dieser Teil wird abgeschnitten",
  nameCovered: "Die Figur steht auf dem Namen",
  topples: (degrees) => `Fällt um, wenn man sie um ${degrees} kippt`,
  topplesNow: "Fällt um",
  cavity: (volume) => `Hohlraum von ${volume}`,
  willBreak: "Bricht wahrscheinlich",
  safer: (mm) => `${mm} wären sicherer`,
  thinnerThan: (mm) => `Dünner als ${mm}`,
  tooThin: (mm) => `Dünner als ${mm}, bricht wahrscheinlich`,
  topplesWhy: "Zu viel Gewicht auf einer Seite",
  cavityWhy: "Rundum geschlossen, es kommt nichts heraus",
  thick: (mm) => `${mm} dick`,
  long: (mm) => `${mm} lang`,
  leftOut: (mm) => `weggelassen, ${mm} lang`,
  fallsOver: "fällt um",
  hollow: "hohl",
  over: (mm) => `${mm} über dem Rand`,
  underFigure: "unter der Figur",
  measured: (accuracy) => `Auf ±${accuracy} genau gemessen.`,
  rule: (limit) => `Die ${limit} sind eine Faustregel.`,
  rules: (leg, part) => `Die ${leg} und die ${part} sind Faustregeln.`,
  byHand: "Stört dich noch etwas? Tipp oder klick auf die Figur.",

  goodToKnow: (notes) => `Gut zu wissen: ${notes}`,
  notes: {
    looseParts: (parts, mm) =>
      parts === 1
        ? `Ein loses Teil des 3D-Modells wurde weggelassen. Es war ${mm} lang.`
        : `${parts} lose Teile des 3D-Modells wurden weggelassen, das längste war ${mm} lang.`,
    levelled: (degrees) => `Die Figur wurde um ${degrees} gekippt, damit sie flach steht.`,
    notLevelled: (degrees) =>
      `Um flach zu stehen, müsste die Figur um ${degrees} gekippt werden. Deshalb blieb sie, wie sie ist. Vielleicht ist die falsche Seite oben.`,
    madeUp: (percent) =>
      `Mindestens ${percent} der Oberfläche fehlten im 3D-Modell. Was du dort siehst, ist eine Vermutung.`,
    madeUpHere: "Vermutung",
    filled: (volume) => `Verborgene Hohlräume von ${volume} wurden gefüllt.`,
    strands: "Haare oder Fell sind Strähne für Strähne zu dünn zum Drucken und wurden zu dickeren Büscheln verbunden.",
    onFeet: (degrees) => `Die Figur wurde um ${degrees} gekippt, damit sie auf ihren Füßen steht.`,
    legsFitted: (longer, shorter) =>
      `Dafür wurden Beine ${[longer && `bis zu ${longer} länger`, shorter && `bis zu ${shorter} kürzer`].filter(Boolean).join(" und ")}.`,
    raisedFoot: (mm, isOnBase) => {
      const [above, touch] = isOnBase ? ["dem Sockel", "den Sockel"] : ["dem Boden", "den Boden"]
      return `Ein Teil endet ${mm} über ${above}, etwa eine gehobene Pfote oder ein Schwanz. Soll es ${touch} berühren, kipp die Figur.`
    },
    tookOff: (mm) => `Ein Teil von ${mm} Länge wurde entfernt.`,
    noEffect: (tool) => `Eine Reparatur wirkt nicht mehr: „${tool}“.`,
    showRaw: "3D-Modell zeigen",
  },

  place: (mm) => `Diese Stelle, ${mm} hoch`,
  backToList: "Zurück zur Liste",
  tool: "Was tun?",
  tools: {
    thicken: "Verdicken",
    smooth: "Glätten",
    "close-hole": "Loch schließen",
    remove: "Entfernen",
    "cut-flat": "Unterseite gerade schneiden",
  },
  toolWhat: {
    thicken: "Trägt hier Material auf, zum Rand hin immer weniger.",
    smooth: "Ebnet eine raue Stelle. Feine Details gehen mit verloren.",
    "close-hole": "Klick in die Mitte des Lochs. Es muss in die Stelle passen. Eine flache Delle bleibt.",
    remove: "Nimmt das dünne Teil hier ab und alles, was nur daran hängt. Klick dorthin, wo es aus dem Körper kommt.",
    "cut-flat": "Schneidet alles unter der blaugrünen Fläche ab.",
  },
  onlyThin: (mm) => `Trägt nur dort Material auf, wo es dünner als ${mm} ist.`,
  reach: "Größe der Stelle",
  amount: "Material je Seite",
  strength: "Stärke",
  cut: "Wie viel wegfällt",
  doIt: {
    thicken: (mm) => `Um ${mm} verdicken`,
    strengthen: "Hier verstärken",
    smooth: "Hier glätten",
    "close-hole": "Loch schließen",
    remove: "Teil entfernen",
    "cut-flat": (mm) => `${mm} abschneiden`,
  },
  noMore: "Mehr als frühere Reparaturen kann die App hier nicht auftragen.",
  done: {
    thicken: (mm) => `Auf jeder Seite ${mm} dicker`,
    thickenHere: "Hier verdickt",
    strengthen: (mm) => `Verstärkt, was dünner als ${mm} war`,
    notThicker: "Nichts wurde dicker, weil eine frühere Reparatur hier schon so viel aufträgt",
    smooth: "Geglättet",
    "close-hole": "An dieser Stelle aufgefüllt",
    remove: (mm) => `Teil von ${mm} Länge entfernt`,
    removed: "Teil entfernt",
    "cut-flat": (mm) => `${mm} von der Unterseite abgeschnitten`,
    several: (places) => `${places} Stellen verstärkt`,
    by: (who, done) => `${who}: ${done}`,
  },
}
