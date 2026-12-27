import { expect, test } from "vitest"

import { daysAgo, formats, parseNumber } from "./formats"

test("numbers follow the language", () => {
  const [en, de] = [formats("en-GB"), formats("de-DE")]
  expect([en.mm(2.5), de.mm(2.5)]).toEqual(["2.5\u00a0mm", "2,5\u00a0mm"])
  expect([en.mm(4), de.mm(4.04)]).toEqual(["4\u00a0mm", "4\u00a0mm"])
  expect(de.degrees(-90)).toBe("−90°")
  // Something is never 0 GB.
  expect([1.01e10, 600, 0].map(de.gigabytes)).toEqual(["10,1\u00a0GB", "0,1\u00a0GB", "0\u00a0GB"])
  // Nearly nothing has no sign.
  expect([en.number(-0.04), en.mm(-0)]).toEqual(["0", "0\u00a0mm"])
})

test("what somebody types is a number with a point or a comma", () => {
  expect(["2.5", "2,5", " 70 ", "-90"].map(parseNumber)).toEqual([2.5, 2.5, 70, -90])
  expect(["", " ", "70 mm", "1.000,5"].map(parseNumber)).toEqual([undefined, undefined, undefined, undefined])
})

test("yesterday begins at midnight", () => {
  const now = new Date(2027, 0, 3, 0, 30)
  expect(daysAgo(new Date(2027, 0, 2, 23, 59), now)).toBe(1)
  expect(daysAgo(new Date(2027, 0, 3, 0, 1), now)).toBe(0)
  expect(daysAgo(new Date(2026, 11, 31, 12), now)).toBe(3)
})

test("a day of another year has its year", () => {
  const now = new Date(2027, 0, 3)
  const { day } = formats("de-DE")
  expect(day(new Date(2027, 0, 1), now)).toBe("1. Jan.")
  expect(day(new Date(2026, 11, 20), now)).toBe("20. Dez. 2026")
})
