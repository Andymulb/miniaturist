import { expect, test } from "vitest"

import { Together } from "./together"

type Side = { turn: number; tilt: number }

/** Only notes from where it is seen. */
class Seen {
  onTurn?: (side: Side) => void
  sides: Side[] = []
  turnTo(side: Side) {
    this.sides.push(side)
  }
}

test("who turns one turns all, and a later one joins them", () => {
  const all = new Together()
  const [first, second, late] = [new Seen(), new Seen(), new Seen()]
  all.join(first)
  const leave = all.join(second)
  expect(second.sides).toEqual([])
  first.onTurn!({ turn: 30, tilt: 5 })
  second.onTurn!({ turn: 40, tilt: 6 })
  expect(first.sides).toEqual([{ turn: 40, tilt: 6 }])
  expect(second.sides).toEqual([{ turn: 30, tilt: 5 }])
  leave()
  expect(second.onTurn).toBeUndefined()
  all.join(late)
  expect(late.sides).toEqual([{ turn: 40, tilt: 6 }])
  late.onTurn!({ turn: 50, tilt: 7 })
  expect(second.sides).toHaveLength(1)
  expect(first.sides).toHaveLength(2)
})
