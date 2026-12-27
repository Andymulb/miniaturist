import { expect, test } from "vitest"

import { addressOf, parseAddress } from "./address"

test("the address names the project and the step", () => {
  expect(parseAddress("#/rex/repair")).toMatchObject({ project: "rex", step: "repair" })
  expect(parseAddress(addressOf("rex", "base"))).toMatchObject({ project: "rex", step: "base" })
  expect(parseAddress(addressOf("rex", "drafts"))).toMatchObject({ project: "rex", step: "drafts" })
  expect(parseAddress("#/rex")).toMatchObject({ project: "rex", step: null })
  expect(parseAddress("#/rex/somewhere")).toMatchObject({ project: "rex", step: null })
  for (const start of ["", "#", "#/", addressOf()]) expect(parseAddress(start).project).toBeNull()
})

test("the engine sends a ticket, and an agent the question to answer", () => {
  expect(parseAddress("#ticket=5f3a")).toMatchObject({ ticket: "5f3a", work: null, project: null })
  expect(parseAddress("#work=7&ticket=5f3a")).toMatchObject({ ticket: "5f3a", work: "7" })
})
