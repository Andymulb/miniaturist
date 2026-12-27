import { expect, test } from "vitest"

import { lackOf } from "./lack"

/** A picture of 100 x 80 pixels with a subject in this box. */
function picture(left: number, top: number, right: number, bottom: number) {
  const [width, height] = [100, 80]
  const values = new Uint8Array(width * height)
  for (let y = top; y < bottom; y++) values.fill(255, y * width + left, y * width + right)
  return { width, height, values }
}

test("a photo that cuts something off is told from one that is only narrow", () => {
  expect(lackOf(picture(10, 10, 90, 70), 1000)).toBeNull()
  expect(lackOf(picture(10, 10, 90, 80), 1000)).toBe("cut_off")
  expect(lackOf(picture(0, 10, 60, 70), 1000)).toBe("cut_off")
  // A paw at the lower edge hides nothing.
  const paw = picture(10, 10, 90, 70)
  for (let y = 70; y < 80; y++) paw.values.fill(255, y * 100 + 20, y * 100 + 27)
  expect(lackOf(paw, 1000)).toBeNull()
})

test("what counts is the size in the photo itself", () => {
  const small = picture(40, 30, 60, 50)
  expect(lackOf(small, 1000)).toBe("small")
  expect(lackOf(small, 2000)).toBeNull()
  expect(lackOf(picture(0, 0, 0, 0), 1000)).toBeNull()
})
