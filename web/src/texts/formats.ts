/** Numbers, places and times as one writes them in a language. `locale` is for example "de-AT". */
export function formats(locale: string) {
  const plain = new Intl.NumberFormat(locale, { maximumFractionDigits: 1, signDisplay: "negative" })
  const clock = new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" })
  const day = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short" })
  const dayOfYear = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", year: "numeric" })
  return {
    /** One decimal place, or none if that is 0, as in the sentences of the engine. */
    number: (value: number) => plain.format(value),
    mm: (value: number) => `${plain.format(value)}\u00a0mm`,
    /** Small ones in mm³, others in cm³. */
    volume: (mm3: number) => (mm3 < 1000 ? `${plain.format(mm3)}\u00a0mm³` : `${plain.format(mm3 / 1000)}\u00a0cm³`),
    /** Never 0 for something. */
    gigabytes: (bytes: number) => `${plain.format(Math.max(bytes / 1e9, bytes > 0 ? 0.1 : 0))}\u00a0GB`,
    /** Whole minutes, at least one. */
    minutes: (seconds: number) => Math.max(1, Math.round(seconds / 60)),
    percent: (share: number) => `${Math.floor(100 * share + 1e-6)}\u00a0%`,
    degrees: (value: number) => `${plain.format(value).replace("-", "−")}°`,
    time: (when: Date) => clock.format(when),
    day: (when: Date, now = new Date()) => (when.getFullYear() === now.getFullYear() ? day : dayOfYear).format(when),
  }
}

/** Reads a number that somebody typed: "2,5" and "2.5" are the same. Undefined if it isn't one. */
export function parseNumber(text: string): number | undefined {
  const value = Number(text.trim().replace(",", "."))
  return text.trim() === "" || !Number.isFinite(value) ? undefined : value
}

/** How many days ago something was, by the calendar: 0 for today, 1 for yesterday. */
export function daysAgo(when: Date, now = new Date()): number {
  const midnight = (day: Date) => new Date(day.getFullYear(), day.getMonth(), day.getDate()).getTime()
  return Math.round((midnight(now) - midnight(when)) / 86_400_000)
}
