import { expect, test } from "vitest"

import { settle, whatToDo, type Draft } from "./draft"

const isSame = (typed: string, value: string) => typed.trim() === value
const after = (draft: Partial<Draft>, value: string) => settle({ text: "Rex", over: "Luna", ...draft }, value, isSame)

test("what somebody is typing stays when an agent changes the same value", () => {
  expect(after({}, "Bello")).toMatchObject({ text: "Rex", over: "Luna" })
  expect(after({ asked: "Rex" }, "Bello")).toMatchObject({ text: "Rex", over: "Luna" })
})

test("nothing is left once it is as the person wanted", () => {
  expect(after({ asked: "Rex" }, "Rex")).toBeNull()
  expect(after({ text: "Rex " }, "Rex")).toBeNull()
})

test("whoever types on while the first text is on its way hasn't been overwritten", () => {
  expect(after({ text: "Rexi", asked: "Rex" }, "Rex")).toEqual({ text: "Rexi", over: "Rex", asked: undefined })
})

const todo = (draft: Partial<Draft>, value: string, again = false) =>
  whatToDo({ text: "Rex", over: "Luna", ...draft }, { value, isSame, isValid: (text) => text !== "" }, again)

test("whoever leaves a field lets it count, but never over the change of an agent", () => {
  expect(todo({}, "Luna")).toBe("send")
  expect(todo({}, "Bello")).toBe("wait")
  expect(todo({}, "Bello", true)).toBe("send")
  // On a phone, the keys for numbers have no Return.
  expect(todo({ isKnowing: true }, "Bello")).toBe("send")
  // The agent has changed it once more.
  expect(after({ isKnowing: true }, "Balu")).toMatchObject({ isKnowing: false })
  // The agent wrote the same.
  expect(todo({}, "Rex")).toBe("drop")
})

test("what was refused is only asked for again with Return", () => {
  expect(todo({ asked: "Rex" }, "Luna")).toBe("wait")
  expect(todo({ asked: "Rex" }, "Luna", true)).toBe("send")
  expect(todo({ asked: "Rexo" }, "Luna")).toBe("send")
  expect(todo({ text: " " }, "Luna")).toBe("drop")
})
