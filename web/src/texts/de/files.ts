import type { files as english } from "../en/files"

export const files: typeof english = {
  title: "Foto und Modell",
  line: (height, photos) =>
    `${height} hoch, ${photos === 0 ? "kein Foto" : photos === 1 ? "1 Foto" : `${photos} Fotos`}`,
  name: "Name der Figur",
  height: "Höhe",
  heightHint: "Ohne Sockel",
  method: "Drucken mit",
  methods: {
    "filament-0.4": "Filament, 0,4-mm-Düse",
    "filament-0.2": "Filament, 0,2-mm-Düse",
    "print-service": "Druckdienst, Pulver",
  },
  models: "3D-Modell",
  modelsHint: "Aus dem ausgewählten wird die Figur.",
  photos: "Fotos",
  add: "Dateien hinzufügen",
  noSubject: "Kein Motiv gefunden",
  subjects: (subjects) => `${subjects} Motive gefunden`,
  ownCutOut: "Mit deinem Umriss",
  correct: "Umriss korrigieren",
  correctOf: (photo) => `Umriss in ${photo} korrigieren`,
  takeOut: (photo) => `${photo} entfernen`,
  noPhoto: "Ohne Foto lässt sich nicht prüfen, ob die Figur dem Motiv ähnelt.",
  onePhoto: "Ein zweites Foto von einer anderen Seite prüft auch die Tiefe.",
  whichSide: "Zeigen, welche Seite oben ist",
  whichSideHow: "Dreh das 3D-Modell, bis es auf dem Bildschirm aufrecht steht.",
  inPhoto: "So steht sie auf dem Foto",
  upright: "So steht sie richtig",
  leaveAsItWas: "So lassen, wie es war",
}
