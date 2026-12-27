import { existsSync, readdirSync, readFileSync, renameSync, rmSync } from "node:fs"

import type { Locator, Page } from "@playwright/test"

import { animalFromAi } from "./animal"
import { drop, expect, test } from "./app"

/** A button by its words, or by how they begin. */
const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name, exact: true })
const press = (page: Page, name: string | RegExp) => button(page, name).click()

/** Clicks on the flank of the animal, `down` from the upper edge of the picture. */
async function clickOnFigure(page: Page, down = 0.55) {
  const { x, y, width, height } = (await page.locator("main canvas").first().boundingBox())!
  await page.mouse.click(x + 0.5 * width, y + down * height)
}

/** One stroke with the brush, down through the animal. */
async function paint(page: Page, photo: RegExp) {
  const { x, y, width, height } = (await page.getByRole("img", { name: photo }).boundingBox())!
  await page.mouse.move(x + 0.75 * width, y + 0.2 * height)
  await page.mouse.down()
  await page.mouse.move(x + 0.75 * width, y + 0.4 * height, { steps: 5 })
  await page.mouse.up()
}

/** The class of the one button that comes next. */
const FILLED = /(^|\s)bg-primary(\s|$)/

type Point = [number, number]

/** Fingers on the screen, each from one place to another. */
async function pull(page: Page, ...ways: [from: Point, to: Point][]) {
  const cdp = await page.context().newCDPSession(page)
  const at = (share: number) =>
    ways.map(([from, to], id) => ({
      id,
      x: from[0] + share * (to[0] - from[0]),
      y: from[1] + share * (to[1] - from[1]),
    }))
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: at(0) })
  for (let step = 1; step <= 10; step++) {
    await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: at(step / 10) })
  }
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
}

/** Pulls with the mouse, and tells what the page says before the hand lets go. */
async function dragWith(page: Page, [x, y]: Point, [right, down]: Point, meanwhile?: () => Promise<unknown>) {
  await page.mouse.move(x, y)
  await page.mouse.down()
  await page.mouse.move(x + right, y + down, { steps: 10 })
  await meanwhile?.()
  await page.mouse.up()
}

/** The middles of the handles on the figure, once the view stands still. */
async function handles(page: Page): Promise<Point[]> {
  const all = page.locator("[data-handle] > div")
  const read = () => all.evaluateAll((them) => them.map((it) => it.getBoundingClientRect().toJSON()))
  let last = ""
  await expect
    .poll(async () => {
      const now = JSON.stringify(await read())
      const isStill = now === last && now !== "[]"
      last = now
      return isStill
    })
    .toBe(true)
  return JSON.parse(last).map((at: DOMRect): Point => [at.x + at.width / 2, at.y + at.height / 2])
}

const middle = (a: Point, b: Point): Point => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]
const number = (page: Page, name: string) => page.getByRole("textbox", { name, exact: true })
const valueOf = async (page: Page, name: string) => Number(await number(page, name).inputValue())
/** The switch between stand, base and name. */
const part = (page: Page, name: RegExp) =>
  page.getByRole("group", { name: "What you want to change" }).getByRole("button", { name })
const canBePrinted = (page: Page, answer: string) => button(page, new RegExp(`^Can it be printed\\?.*${answer}`))

const LAPTOP = { viewport: { width: 1280, height: 800 } }
const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true }
const DEVICES = [
  ["a laptop", LAPTOP],
  ["a phone", PHONE],
] as const

test("somebody with a 3D model: from the drop to the files for printing", async ({ app, files }) => {
  const { page } = app
  await app.open()
  await expect(page.getByRole("heading", { name: "Turn a photo into a figure" })).toBeVisible()
  await expect(page.getByText(/^Already have a 3D model\? Drop it here in the same way/)).toBeVisible()
  await app.drop(files.stub, files.photo)
  await expect(page).toHaveURL(/#\/luna/)

  // The model has no tail.
  await expect(button(page, /^Does it match the photo\?.*Differs: 15\.\d mm missing$/)).toBeVisible()
  await press(page, "Look at the difference")
  await expect(page.getByText("Only another 3D model can bring this back.")).toBeVisible()
  // Most people have no other one, so the filled button leads on.
  await expect(button(page, "Go on as it is")).toBeVisible()
  const chooser = page.waitForEvent("filechooser")
  await press(page, "Use another 3D model")
  await (await chooser).setFiles(files.whole)
  await expect(button(page, /^Does it match the photo\?.*Outline matches to within/)).toBeVisible()

  // A click opens the tools only on the figure.
  const byHand = page.getByText(/Something else wrong\? Tap or click the figure\.$/)
  await press(page, "3D model")
  await expect(button(page, /^4 legs, /)).toBeVisible()
  await expect(byHand).toBeHidden()
  await press(page, "Figure")
  await expect(byHand).toBeVisible()
  await press(page, "Strengthen all 4 places")
  await expect(page.getByText("Strengthened 4 places", { exact: true })).toBeVisible()
  await expect(page.getByText("was added")).toBeVisible()
  await press(page, "Next: Base and name")
  const name = page.getByLabel("Name on the base")
  // The base is still empty, and the field says the same.
  await expect(name).toHaveValue("")
  await name.fill("W".repeat(100))
  await press(page, "Next: Colours")
  await expect(page.getByText(/^The name doesn’t fit/)).toBeVisible()
  await expect(name).toBeVisible()
  // Whatever somebody has typed counts, even if nobody presses "Write".
  await name.fill("Luna II")
  await press(page, /^Export/)
  await expect(button(page, "Base and name Oval, “Luna II”")).toBeVisible()
  await page.getByRole("region", { name: "Export" }).getByRole("button", { name: "Export" }).click()
  await expect(page.getByText(/^Exported: Today/)).toBeVisible()
  const written = () => readdirSync(app.home("luna/export")).toSorted()
  expect(written()).toEqual(["Luna.3mf", "Luna.png", "Luna.stl"])
  await expect(page.getByText(/^Open Luna\.3mf in your slicer\./)).toBeVisible()
  await expect(button(page, "New figure")).toBeVisible()

  // Somebody has deleted them. Only then can one export the same again.
  await expect(button(page, "Export again")).toHaveCount(0)
  rmSync(app.home("luna/export"), { recursive: true })
  await press(page, "Show the files in the Finder")
  await expect(page.getByText("The files aren’t there any more.")).toBeVisible()
  await expect(page.getByText(/^Open Luna\.3mf in your slicer\./)).toBeHidden()
  await press(page, "Export again")
  await expect(button(page, "Show the files in the Finder")).toBeEnabled()
  expect(written()).toHaveLength(3)
})

/** Presses a button that opens the file dialog, and chooses there. Returns which files it offers. */
async function choose(page: Page, name: string, ...files: string[]) {
  const dialog = page.waitForEvent("filechooser")
  await press(page, name)
  const chooser = await dialog
  await chooser.setFiles(files)
  return chooser.element().getAttribute("accept")
}

test("a new person: from a photo to a figure", async ({ app, files }) => {
  const { page } = app
  app.pretendAi()
  app.hold()
  await app.open()
  await choose(page, "Choose photos", files.photo)

  // The outline is worth a look first. Nothing of the steps is there without a figure.
  await expect(page.getByRole("heading", { name: "Is the outline right?" })).toBeVisible()
  await expect(button(page, "Correct the outline")).toBeVisible()
  await expect(page.getByRole("group", { name: "What you see" })).toHaveCount(0)
  await expect(button(page, /^(Photo and model|Can it be printed|History|Undo)/)).toHaveCount(0)
  await expect(page.getByText(/^First, Miniaturist loads its AI model once: about 10\.1\sGB\./)).toBeVisible()
  await expect(page.getByRole("link", { name: "licence" })).toHaveAttribute("href", /^https:\/\/ai\.meta\.com\//)
  // Nobody has measured it here, so nobody says how long it takes.
  await expect(page.getByText("You get 3 drafts to choose from.", { exact: true })).toBeVisible()
  await press(page, "Load it and make the 3D model")
  await expect(page.getByRole("heading", { name: "Loading the AI model" })).toBeVisible()
  await expect(page.getByText(/^4\sGB of 10\.1\sGB are here\. You can close this window/)).toBeVisible()
  await expect(page.getByRole("progressbar")).toHaveAttribute("aria-valuenow", /^(39|40)$/)

  // Nothing is lost when the page goes, and one can stop.
  await page.reload()
  await press(page, "Stop")
  await expect(button(page, "Load it and make the 3D model")).toBeVisible()
  await expect(page.getByText(/^(This was stopped|The app says)/)).toHaveCount(0)
  app.letGo()
  await press(page, "Load it and make the 3D model")

  await expect(page.getByRole("heading", { name: "Which draft fits best?" })).toBeVisible()
  await expect(page.getByRole("radio")).toHaveCount(3)
  await expect(page.getByRole("radio", { checked: true })).toHaveCount(0)
  await expect(button(page, "Finish the chosen draft")).toBeDisabled()
  // The list says the same, and leads back to here.
  await page.getByRole("link", { name: "Miniaturist" }).click()
  await expect(page.getByRole("listitem").getByText("3 drafts to choose from")).toBeVisible()
  await page.getByRole("link", { name: "Luna" }).click()

  // A click into the picture chooses the draft, and pulling only turns it.
  const second = page.getByRole("img", { name: "Draft 2" })
  const { x, y, width, height } = (await second.boundingBox())!
  const before = await second.screenshot()
  await page.mouse.move(x + width / 2, y + height / 2)
  await page.mouse.down()
  await page.mouse.move(x + width / 2 + 120, y + height / 2, { steps: 4 })
  await page.mouse.up()
  await expect.poll(async () => (await second.screenshot()).equals(before)).toBe(false)
  await expect(page.getByRole("radio", { checked: true })).toHaveCount(0)
  await second.click()
  await expect(page.getByRole("radio", { name: "Draft 2" })).toBeChecked()

  app.hold()
  await press(page, "Finish draft 2")
  await expect(page.getByRole("heading", { name: "Draft 2 is being finished" })).toBeVisible()
  await page.reload()
  await expect(page.getByRole("heading", { name: "Draft 2 is being finished" })).toBeVisible()
  const wasAsked = await isAskedAgain(page)
  app.letGo()
  // From here on, it is the same as with any 3D model.
  await expect(button(page, /^Does it match the photo\?.*Outline matches to within/)).toBeVisible()
  await expect(button(page, /^Check and repair/)).toHaveAttribute("aria-expanded", "true")
  expect(await wasAsked()).toBe(false)
  await press(page, "Strengthen all 4 places")
  await expect(button(page, "Undo: strengthened 4 places")).toBeVisible()
  await expect(button(page, "Next: Base and name")).toBeVisible()
})

/** From now on, looks whether the choice of a draft flashes up. The facts of the project take longer, as over a network. */
async function isAskedAgain(page: Page): Promise<() => Promise<boolean>> {
  await page.route("**/api/run", async (route) => {
    if (route.request().postDataJSON().operation === "get_project") await new Promise((go) => setTimeout(go, 300))
    await route.continue()
  })
  await page.evaluate(() => {
    const look = () => {
      const titles = [...document.querySelectorAll("h2")].map((title) => title.textContent)
      if (titles.includes("Which draft fits best?")) document.body.dataset.asked = ""
    }
    new MutationObserver(look).observe(document.body, { childList: true, subtree: true, characterData: true })
  })
  return async () => {
    await page.unroute("**/api/run")
    return page.evaluate(() => "asked" in document.body.dataset)
  }
}

/** Waits until each draft can be turned. */
const areLoaded = async (page: Page) => {
  await expect(page.locator("main canvas").first()).toBeVisible()
  await expect(page.locator("main [data-slot=spinner]")).toHaveCount(0)
}

for (const [device, use] of DEVICES) {
  test.describe(`on ${device}`, () => {
    test.use(use)
    test("all drafts turn together, and each keeps its size", async ({ app, files }) => {
      const { page } = app
      app.pretendAi()
      app.run("new", "Luna", files.photo)
      app.run("drafts", "--yes", "--no-open", "--project", "luna")
      await app.open("#/luna")
      const drafts = [1, 2, 3].map((number) => page.getByRole("img", { name: `Draft ${number}` }))
      await areLoaded(page)
      const look = () => Promise.all(drafts.map((draft) => draft.screenshot()))
      /** Which of them look other than before, once nothing moves any more. */
      const changedBy = async (change: () => Promise<void>) => {
        let before = await look()
        await expect(async () => {
          const now = await look()
          const isStill = now.every((picture, i) => picture.equals(before[i]))
          before = now
          expect(isStill).toBe(true)
        }).toPass()
        await change()
        await page.waitForTimeout(300)
        return (await look()).map((picture, i) => !picture.equals(before[i]))
      }
      const { x, y, width, height } = (await drafts[0].boundingBox())!
      const [right, down] = [x + width / 2, y + height / 2]
      expect(await changedBy(() => dragWith(page, [right, down], [60, 20]))).toEqual([true, true, true])
      expect(await changedBy(() => drafts[1].press("ArrowLeft"))).toEqual([true, true, true])
      expect(await changedBy(() => drafts[1].press("+"))).toEqual([false, true, false])
      await expect(page.getByRole("radio", { checked: true })).toHaveCount(0)
      await page.mouse.click(right, down)
      await expect(page.getByRole("radio", { name: "Draft 1" })).toBeChecked()

      // One that comes later is seen from the same side: like the first one, which has the same shape.
      app.run("drafts", "--yes", "--no-open", "--more", "--project", "luna")
      await areLoaded(page)
      const fourth = await page.getByRole("img", { name: "Draft 4" }).screenshot()
      await button(page, "Drafts 1 to 3").click()
      await areLoaded(page)
      // The line around the chosen one would be another difference.
      await page.getByRole("radio", { name: "Draft 2" }).click()
      await expect.poll(async () => (await drafts[0].screenshot()).equals(fourth)).toBe(true)
    })

    for (const [locale, isLoose, inUse] of [
      ["en-GB", "A large piece is loose", "your figure now"],
      ["de-DE", "Ein großes Stück ist lose", "jetzt deine Figur"],
    ] as const) {
      test.describe(`in ${locale}`, () => {
        test.use({ locale })
        test("a large loose piece is named inside the draft's picture", async ({ app, files }) => {
          const { page } = app
          app.pretendAi()
          app.save("stub.ply", animalFromAi({ tail: false, isLoose: true }))
          app.run("new", "Luna", files.photo)
          app.run("drafts", "--yes", "--no-open", "--project", "luna")
          app.run("finish", "1", "--project", "luna")
          await app.open("#/luna/drafts")
          const labels = page.getByText(isLoose, { exact: true })
          await expect(labels).toHaveCount(2)
          await expect(page.getByRole("radio", { name: isLoose })).toHaveCount(2)
          await expect(page.getByRole("radio", { name: /2/ })).not.toHaveAccessibleName(new RegExp(isLoose))
          const used = (await page.getByText(inUse, { exact: true }).boundingBox())!
          for (const [i, number] of [1, 3].entries()) {
            const picture = page.getByRole("img", { name: new RegExp(`${number}$`) })
            const [inside, label] = [(await picture.boundingBox())!, (await labels.nth(i).boundingBox())!]
            expect(label.x).toBeGreaterThan(inside.x)
            expect(label.y).toBeGreaterThan(inside.y)
            expect(label.x + label.width).toBeLessThan(inside.x + inside.width)
            expect(label.y + label.height).toBeLessThan(inside.y + inside.height)
            // One below the other.
            if (number === 1) expect(label.y >= used.y + used.height || label.y + label.height <= used.y).toBe(true)
          }
          // It is no button, but lies on the picture, which chooses its draft.
          await areLoaded(page)
          await labels.last().click({ force: true })
          await expect(page.getByRole("radio", { name: /3/ })).toBeChecked()
        })
      })
    }
  })
}

test("another draft, more of them, and one that is chosen before the others are done", async ({ app, files }) => {
  const { page } = app
  app.pretendAi()
  app.run("new", "Luna", files.photo)
  app.run("drafts", "--yes", "--no-open", "--project", "luna")
  await app.open("#/luna")
  await page.getByRole("radio", { name: "Draft 1" }).click()
  await press(page, "Finish draft 1")
  // It has no tail, so another draft is what helps.
  await press(page, "Look at the difference")
  await press(page, "Choose another draft")
  await expect(page).toHaveURL(/#\/luna\/drafts$/)
  await expect(page.getByText("your figure now")).toBeVisible()
  await expect(button(page, /^(History|Undo|Can it be printed)/)).toHaveCount(0)

  app.hold()
  await press(page, "Make 3 more drafts")
  await expect(page.getByRole("heading", { name: "Draft 4 of 6 is being made" })).toBeVisible()
  await expect(page.getByText("waiting")).toHaveCount(2)
  // The figure can be worked on meanwhile, and the way back is where the 3D model is.
  await press(page, "Keep the figure as it is")
  await expect(button(page, "Go on as it is")).toBeEnabled()
  await press(page, /^Photo and model/)
  await expect(page.getByText("Draft 1 from Luna.png")).toBeVisible()
  await press(page, "Choose another draft")
  await press(page, "Drafts 1 to 3")
  await page.getByRole("radio", { name: "Draft 2" }).click()
  await expect(page.getByText(/Then no more drafts are made\.$/)).toBeVisible()
  await press(page, "Finish draft 2")
  await expect(page.getByRole("heading", { name: "Draft 2 is being finished" })).toBeVisible()
  const wasAsked = await isAskedAgain(page)
  app.letGo()
  await expect(button(page, /^Does it match the photo\?.*Outline matches to within/)).toBeVisible()
  await expect(page).toHaveURL(/#\/luna$/)
  expect(await wasAsked()).toBe(false)
  await expect(page.getByText(/^(This was stopped|The app says)/)).toHaveCount(0)
  await press(page, "Undo: new 3D model")
  await expect(button(page, /^Does it match the photo\?.*Differs/)).toBeVisible()

  // Whoever looks for another draft may also bring a 3D model.
  await press(page, /^Photo and model/)
  await press(page, "Choose another draft")
  await press(page, "Back to the photo")
  await choose(page, "I already have a 3D model", files.whole)
  await expect(button(page, /^Does it match the photo\?.*Outline matches to within/)).toBeVisible()
  await expect(page).toHaveURL(/#\/luna$/)
})

test("whatever goes wrong on the way to a 3D model is told with what helps", async ({ app, files }) => {
  const { page } = app
  app.pretendAi()
  app.run("new", "Luna", files.photo)
  await app.open("#/luna")
  app.trouble("not_loaded")
  await press(page, "Load it and make the 3D model")
  await expect(page.getByText(/^The AI model didn’t arrive completely\. Check the internet connection/)).toBeVisible()
  app.trouble("photo_refused")
  await press(page, "Load it and make the 3D model")
  await expect(page.getByText(/^The photo seems to show nudity\./)).toBeVisible()
  // Another photo is one click away, and the page shows that one from then on.
  await choose(page, "Add another photo", app.save("Bella.png", readFileSync(files.photo)))
  await expect(page.getByText("2 of 2")).toBeVisible()
  await expect(page.getByText(/^The 3D model is made from the photo that you see\./)).toBeVisible()
  app.trouble(null)
  await press(page, "Load it and make the 3D model")
  await expect(page.getByRole("radio")).toHaveCount(3)
  expect(JSON.parse(app.run("show", "luna", "--json")).data.drafts[0].photo).toBe("photo-2")

  // Whoever stops it keeps what is there.
  app.hold()
  await press(page, "Make 3 more drafts")
  await expect(page.getByRole("heading", { name: "Draft 4 of 6 is being made" })).toBeVisible()
  await press(page, "Stop")
  await expect(page.getByRole("heading", { name: "Which draft fits best?" })).toBeVisible()
  await press(page, "Back to the photo")
  await expect(page.getByRole("heading", { name: "Is the outline right?" })).toBeVisible()
  await press(page, "Back to the drafts")
  await expect(page.getByRole("radio")).toHaveCount(3)

  // Whoever opens the page again while it works still hears why it failed.
  await page.getByRole("radio", { name: "Draft 3" }).click()
  await press(page, "Finish draft 3")
  await expect(page.getByRole("heading", { name: "Draft 3 is being finished" })).toBeVisible()
  await page.reload()
  await expect(page.getByRole("heading", { name: "Draft 3 is being finished" })).toBeVisible()
  app.trouble("no_shape")
  app.letGo()
  await expect(page.getByText(/^The app recognised no shape in the photo/)).toBeVisible()
  await expect(button(page, "Finish the chosen draft")).toBeVisible()
})

test("a photo that shows nothing gets in nobody's way", async ({ app, files }) => {
  const { page } = app
  app.pretendAi()
  // The page is still white.
  app.run("new", "Luna", app.save("Blurred.png", await page.screenshot()))
  await app.open("#/luna")
  await expect(button(page, "Mark the subject in the photo")).toBeVisible()
  await choose(page, "Add another photo", files.photo)
  await expect(page.getByRole("heading", { name: "Is the outline right?" })).toBeVisible()
  await press(page, "Load it and make the 3D model")
  // The tail is there from the photo's side, too.
  await page.getByRole("radio", { name: "Draft 2" }).click()
  await press(page, "Finish draft 2")
  await press(page, "Strengthen all 4 places")
  await expect(button(page, "Next: Base and name")).toBeVisible()

  // Another draft starts without these repairs, and one step brings both back.
  await press(page, /^Photo and model/)
  await press(page, "Choose another draft")
  await page.getByRole("radio", { name: "Draft 1" }).click()
  await press(page, "Finish draft 1")
  await expect(button(page, /^Does it match the photo\?.*Differs/)).toBeVisible()
  await press(page, /^Undo: new 3D model/)
  await expect(button(page, "Next: Base and name")).toBeVisible()
})

test("whoever has a 3D model as well brings it later", async ({ app, files }) => {
  const { page } = app
  await app.open()
  await app.drop(files.photo)
  await expect(page.getByRole("heading", { name: "Is the outline right?" })).toBeVisible()
  await page.getByRole("link", { name: "Miniaturist" }).click()
  await expect(page.getByRole("listitem").getByText("No 3D model yet")).toBeVisible()
  await page.getByRole("link", { name: "Luna" }).click()

  expect(await choose(page, "I already have a 3D model", files.whole)).toBe(".ply,.stl,.obj,.glb,.3mf")
  await expect(button(page, "Strengthen all 4 places")).toBeVisible()
  // "Undo" would only take the 3D model away again.
  await expect(button(page, /^(Undo|Redo)/)).toHaveCount(0)
  await page.keyboard.press("ControlOrMeta+z")
  await press(page, "Strengthen all 4 places")
  await expect(button(page, "Undo: strengthened 4 places")).toBeVisible()
  app.run("undo", "--project", "luna")

  // Somebody takes the 3D model back in the terminal, and the page has a way to it.
  app.run("undo", "--project", "luna")
  await expect(page.getByText("The 3D model was taken back.")).toBeVisible()
  await press(page, "Redo: new 3D model")
  await expect(button(page, "Strengthen all 4 places")).toBeVisible()
})

test("a 3D model that gives no figure opens its page, and that says so once", async ({ app }) => {
  const { page } = app
  // One flat triangle.
  const flat = Buffer.alloc(134)
  flat.writeUInt32LE(1, 80)
  ;[0, 0, 1, 0, 0, 0, 50, 0, 0, 0, 50, 0].forEach((value, i) => flat.writeFloatLE(value, 84 + 4 * i))
  await app.open()
  await app.drop(app.save("Flat.stl", flat))
  await expect(page).toHaveURL(/#\/flat$/)
  await expect(button(page, "Add another model")).toBeVisible()
  await expect(page.getByText(/no figure comes out/i)).toHaveCount(1)
  await expect(page.getByText("The list appears when the figure is ready.")).toHaveCount(0)
})

test("an agent changes the figure and asks for the export", async ({ app, luna }) => {
  const call = await app.agent()
  await expect(button(luna, "Strengthen all 4 places")).toBeVisible()
  await call("set_base", { project: "luna", name: "Bella" })
  await expect(luna.getByText("Claude Code: name “Bella”")).toBeVisible()
  await call("repair", { project: "luna", action: "remove", at: [-27, -8, 20] })
  // Whatever the person does meanwhile, the question names all that the agent has done.
  app.run("base", "--project", "luna", "--height", "5")
  await luna.reload()

  const asked = await call("export", { project: "luna" })
  const question = luna.getByRole("region", { name: "Claude Code wants to export “Luna”" })
  await expect(question.getByText(/^Can it be printed\? Passed, 3 warnings\./)).toBeVisible()
  await expect(question.getByText(/^Does it match the photo\? Differs: \d\.\d\smm missing/)).toBeVisible()
  await expect(question.getByText("Name “Bella”")).toBeVisible()
  await expect(question.getByText(/^removed a part 26\.\d\smm long$/)).toBeVisible()
  await expect(luna.getByText("came off")).toBeVisible()
  const yes = question.getByRole("button", { name: "Export" })
  // No key answers, only a click.
  await expect(yes).toBeEnabled()
  await yes.focus()
  await luna.keyboard.press("Enter")
  await expect(question.getByText("Only a click counts here, no key.")).toBeVisible()
  expect(existsSync(app.home("luna/export/Luna.3mf"))).toBe(false)
  await yes.click()
  await expect(question).toBeHidden()
  const [, work] = asked.match(/work "([^"]+)"/)!
  expect(await call("wait", { work })).toContain("Luna.3mf")
})

test("an agent may only load the AI model after a person has seen its licence", async ({ app, files }) => {
  app.run("new", "Luna", files.photo)
  await app.open("#/luna")
  const call = await app.agent()
  expect(await call("make_drafts", { project: "luna" })).toContain("Only a person may decide this")
  const question = app.page.getByRole("region", { name: "Claude Code wants to make a 3D model from the photo" })
  await expect(question).toContainText("First, Miniaturist loads its AI model once: about 10.1\u00a0GB.")
  await expect(question.getByRole("link", { name: "licence" })).toHaveAttribute("href", /^https:\/\/ai\.meta\.com\//)
  await expect(question.getByRole("button", { name: "Load it and make the 3D model" })).toBeEnabled()
  await question.getByRole("button", { name: "No" }).click()
  await expect(question).toHaveCount(0)
})

test("an agent may only load the part for the colours after a click", async ({ app, files }) => {
  app.pretendAi()
  app.run("new", "Luna", files.photo)
  app.run("drafts", "--yes", "--no-open", "--project", "luna")
  app.run("finish", "2", "--project", "luna")
  await app.open("#/luna")
  const call = await app.agent()
  expect(await call("set_colours", { project: "luna", figure: "photo" })).toContain("Only a person may decide this")
  const question = app.page.getByRole("region", { name: "Claude Code wants to colour the figure" })
  await expect(question).toContainText("For that, Miniaturist loads about 3.5\u00a0GB once.")
  await expect(question.getByRole("link")).toHaveCount(0)
  const yes = question.getByRole("button", { name: "Load it and make the colours" })
  await expect(yes).toBeEnabled()
  await yes.click()
  await expect(button(app.page, "Undo: colours from the photo")).toBeVisible()
})

test("an agent takes the 3D model out again", async ({ app, files }) => {
  const { page } = app
  const call = await app.agent()
  app.run("new", "Luna", files.photo)
  app.run("new", "Bella", files.whole, files.photo)
  await app.open("#/luna")
  const outline = page.getByRole("heading", { name: "Is the outline right?" })
  await expect(outline).toBeVisible()
  await call("add_files", { project: "luna", files: [files.whole] })
  await call("export", { project: "luna" })
  const question = page.getByRole("region", { name: "Claude Code wants to export “Luna”" })
  await question.getByRole("button", { name: "Export" }).click()
  const exported = page.getByText("Claude Code: exported the figure")
  await expect(exported).toBeVisible()
  // Its own change is just gone, and the files of its export no longer matter.
  await call("undo", { project: "luna" })
  await expect(outline).toBeVisible()
  await expect(page.getByText("The 3D model was taken back.")).toBeVisible()
  await expect(button(page, "Redo: new 3D model")).toBeVisible()
  await expect(exported).toBeHidden()

  // Taking out what the person has added is a change of its own, with nothing to show on a figure.
  await page.evaluate(() => (location.hash = "#/bella"))
  await expect(button(page, "Strengthen all 4 places")).toBeVisible()
  await call("undo", { project: "bella" })
  await expect(page.getByText(/^Claude Code: took the 3D model out/)).toBeVisible()
  await expect(button(page, "Show")).toHaveCount(0)
})

test("an agent and the person change the figure at the same moment", async ({ app, luna }) => {
  const call = await app.agent()
  await expect(button(luna, "Strengthen all 4 places")).toBeVisible()
  const agent = call("set_base", { project: "luna", name: "Bella" })
  await press(luna, "Strengthen all 4 places")
  await agent
  // Whichever came first, the page tells what became of the click, and nothing of the other change is lost.
  const done = luna.getByText("Strengthened 4 places", { exact: true })
  await expect(done.or(luna.getByText(/^The figure has just changed/))).toBeVisible()
  const recipe = () => {
    const { history, position } = JSON.parse(readFileSync(app.home("luna/project.json"), "utf8"))
    return history[position].state.recipe
  }
  expect(recipe().base.name).toBe("Bella")
  expect(recipe().repairs).toHaveLength((await done.isVisible()) ? 4 : 0)

  // "Undo" takes back what it says, also if the agent changes something else at that moment.
  const undo = button(luna, /^Undo: /)
  const change = (await undo.getAttribute("aria-label"))!.replace("Undo: ", "")
  await undo.click()
  await expect(button(luna, `Redo: ${change}`)).toBeVisible()
  await call("change_settings", { project: "luna", height_mm: 80 })
  await expect(button(luna, "Undo: height 80 mm")).toBeVisible()
  await expect(button(luna, "Redo")).toBeDisabled()
})

test("a second name that somebody writes while the first is on its way is sent once", async ({ luna }) => {
  const [names, goOn]: [string[], (() => void)[]] = [[], []]
  await luna.route("**/api/run", async (route) => {
    const { operation, input } = route.request().postDataJSON()
    if (operation === "set_base") {
      names.push(input.name)
      await new Promise<void>((resolve) => goOn.push(resolve))
    }
    await route.continue()
  })
  await press(luna, /^Base and name/)
  const name = luna.getByLabel("Name on the base")
  for (const text of ["Rex", "Rexi"]) {
    await name.fill(text)
    await name.press("Enter")
  }
  await expect.poll(() => names).toEqual(["Rex", "Rexi"])
  const answer = luna.waitForResponse((it) => it.request().postDataJSON()?.input?.name === "Rex")
  goOn[0]()
  await (await answer).finished()
  await name.press("Enter")
  goOn[1]()
  await expect(button(luna, "Undo: name “Rexi”")).toBeVisible()
  expect(names).toEqual(["Rex", "Rexi"])
})

test("the way through the app without a mouse", async ({ luna }) => {
  const isThere = () => luna.evaluate(() => document.activeElement !== document.body)
  await button(luna, "Strengthen all 4 places").press("Enter")
  await expect(luna.getByText("Strengthened 4 places", { exact: true })).toBeVisible()
  await expect(button(luna, "Next: Base and name")).toBeEnabled()
  expect(await isThere()).toBe(true)
  // The next button is one step away from where the last one was.
  await luna.keyboard.press("Tab")
  await expect(button(luna, "Next: Base and name")).toBeFocused()
  await luna.keyboard.press("Enter")
  await expect(button(luna, /^Base and name/)).toBeFocused()
})

test("whoever goes back to another figure while files are on their way stays there", async ({ app, luna, files }) => {
  // The engine takes its time with the new one.
  const arrived = new Promise<void>((resolve) =>
    luna.route("**/api/run", async (route) => {
      if (route.request().postDataJSON().operation !== "create_project") return route.continue()
      const response = await route.fetch()
      await luna.waitForTimeout(1500)
      await route.fulfill({ response })
      resolve()
    }),
  )
  await luna.getByRole("link", { name: "Miniaturist" }).click()
  await expect(luna.getByRole("heading", { name: "Your figures" })).toBeVisible()
  await app.drop(files.stub)
  await expect(luna.getByText("Luna.stl")).toBeVisible()
  await luna.goBack()
  await arrived
  await luna.waitForTimeout(300)
  await expect(luna).toHaveURL(/#\/luna$/)
})

test("the program is killed, and the page goes on with the next one", async ({ app, luna }) => {
  await expect(button(luna, "Strengthen all 4 places")).toBeVisible()
  await press(luna, /^Photo and model/)
  app.kill()
  const height = luna.getByRole("textbox", { name: "Height" })
  await height.fill("80")
  await height.press("Enter")
  await expect(luna.getByRole("alertdialog", { name: "Miniaturist has stopped" })).toBeVisible()
  await expect(button(luna, "Copy: miniaturist")).toBeVisible()
  app.run("open")
  await expect(luna.getByRole("alertdialog")).toBeHidden()
  // The page says that the change may be lost, and shows what is true.
  await expect(luna.getByText(/^The connection to the app broke off/)).toBeVisible()
  await expect(height).toHaveValue("70")
  await press(luna, "Next: Check and repair")
  await press(luna, "Strengthen all 4 places")
  await expect(luna.getByText("Strengthened 4 places", { exact: true })).toBeVisible()
})

test("after an update, a figure keeps its picture in the list until somebody opens it", async ({ app, luna }) => {
  await expect(button(luna, "Strengthen all 4 places")).toBeVisible()
  // The next version doesn't find any figure of its own.
  const made = readdirSync(app.home("luna/cache")).find((name) =>
    existsSync(app.home("luna/cache", name, "figure.json")),
  )!
  renameSync(app.home("luna/cache", made), app.home("luna/cache/older"))
  await luna.getByRole("link", { name: "Miniaturist" }).click()
  const card = luna.getByRole("listitem")
  await expect(card.getByText("Not checked yet")).toBeVisible()
  await expect(card.locator("img")).toBeVisible()
  await card.getByRole("link", { name: "Luna" }).click()
  await expect(button(luna, /^Can it be printed\?.*Passed/)).toBeVisible()
  expect(existsSync(app.home("luna/cache", made))).toBe(true)
})

test("another computer in the network, from the password to the downloaded files", async ({ app, files, browser }) => {
  const { page } = app
  await app.open()
  await press(page, "Menu")
  const network = page.getByRole("switch", { name: "Use in the network" })
  await network.click()
  const address = await page.getByText(/^http:\/\/127\.0\.0\.1:\d+$/).innerText()
  const copy = await button(page, /^Copy: [a-z2-9]{10}$/).getAttribute("aria-label")
  const password = copy!.replace("Copy: ", "")

  const other = await (await browser.newContext()).newPage()
  const errors: string[] = []
  other.on("pageerror", ({ message }) => errors.push(message))
  // For a browser, 127.0.0.1 is this computer. The name in the network leads there, too.
  await other.goto(address.replace("127.0.0.1", "macs-name.local"))
  expect(await other.evaluate(() => isSecureContext)).toBe(false)
  const field = other.getByRole("textbox", { name: "Password" })
  await field.fill("aaaaaaaaaa")
  await field.press("Enter")
  await expect(other.getByText(/^This password doesn’t fit/)).toBeVisible()
  await field.fill(` ${password.toUpperCase()}`)
  await press(other, "Open")
  await expect(other.getByText("Everything stays on the computer with Miniaturist.")).toBeVisible()
  await press(other, "Menu")
  await expect(other.getByRole("link", { name: "Licences" })).toBeVisible()
  await expect(other.getByRole("switch")).toHaveCount(0)
  await expect(other.getByText("Connect an agent")).toHaveCount(0)
  await other.keyboard.press("Escape")

  await drop(other, files.whole, files.photo)
  await press(other, "Strengthen all 4 places")
  await expect(other.getByText("Strengthened 4 places", { exact: true })).toBeVisible()
  await press(other, "Photo")
  await press(other, "Correct the outline")
  await press(other, "Take away")
  await paint(other, /^Photo to paint on/)
  await press(other, "Use this outline")
  await expect(button(other, /^Does it match the photo\?.*Differs: .* too much$/)).toBeVisible()
  await press(other, /^Export/)
  await expect(other.getByText("for the slicer")).toBeVisible()
  await expect(other.getByRole("switch")).toHaveCount(0)
  await other.getByRole("region", { name: "Export" }).getByRole("button", { name: "Export" }).click()
  await expect(other.getByText(/^Exported: Today/)).toBeVisible()
  await expect(button(other, "Show in Finder")).toHaveCount(0)
  for (const kind of ["3mf", "stl", "png"]) {
    const [exported] = readdirSync(app.home("luna-with-tail/export")).filter((name) => name.endsWith(kind))
    const saved = other.waitForEvent("download")
    await other
      .getByRole("listitem")
      .getByRole("button", { name: `Download ${exported}` })
      .click()
    expect((await saved).suggestedFilename()).toBe(exported)
    const content = readFileSync(await (await saved).path())
    expect(content.equals(readFileSync(app.home("luna-with-tail/export", exported)))).toBe(true)
  }

  // The filled button takes the file for the slicer.
  const load = button(other, /^Download .*3mf$/).last()
  const saved = other.waitForEvent("download")
  await load.click()
  expect((await saved).suggestedFilename()).toMatch(/3mf$/)

  // The next engine lets it in again.
  app.kill()
  await load.click()
  const away = other.getByRole("alertdialog", { name: "Miniaturist can’t be reached" })
  await expect(away).toBeVisible()
  await expect(button(other, /^Copy/)).toHaveCount(0)
  app.run("open")
  await expect(away).toBeHidden()
  await expect(other.getByText("The files aren’t there any more.")).toHaveCount(0)

  await expect(network).toBeChecked()
  await network.click()
  await expect(network).not.toBeChecked()
  await expect(away).toBeVisible()
  expect(errors).toEqual([])
})

test("from a photo to a figure on another computer, in German and without a mouse", async ({ app, files, browser }) => {
  app.pretendAi()
  await app.open()
  const said = app.run("network", "on")
  const [, address] = /Address: +(\S+)/.exec(said)!
  const [, password] = /Password: (\S+)/.exec(said)!
  const other = await (await browser.newContext({ locale: "de-DE", colorScheme: "dark" })).newPage()
  await other.goto(address.replace("127.0.0.1", "macs-name.local"))
  await other.getByRole("textbox", { name: "Passwort" }).fill(password)
  await other.keyboard.press("Enter")
  await expect(other.getByRole("heading", { name: "Mach aus einem Foto eine Figur" })).toBeVisible()
  await drop(other, files.photo)
  await expect(other.getByRole("link", { name: "Lizenz" })).toBeVisible()
  await button(other, "Laden und 3D-Modell erstellen").press("Enter")
  await expect(other.getByRole("heading", { name: "Welcher Entwurf passt am besten?" })).toBeVisible()

  const first = other.getByRole("radio", { name: "Entwurf 1" })
  await first.press("Space")
  await expect(first).toBeChecked()
  await other.keyboard.press("ArrowRight")
  await expect(other.getByRole("radio", { name: "Entwurf 2" })).toBeChecked()
  await button(other, "Entwurf 2 ausarbeiten").press("Enter")
  await expect(button(other, /^Passt sie zum Foto\?.*Umriss passt/)).toBeVisible()
  expect(await other.evaluate(() => document.activeElement !== document.body)).toBe(true)
})

test("a repair by click, undone and brought back", async ({ luna }) => {
  await expect(button(luna, "Strengthen all 4 places")).toBeVisible()
  await clickOnFigure(luna)
  await luna.getByRole("radio", { name: "Close a hole" }).click()
  await press(luna, "Close the hole")
  await expect(luna.getByText(/^There is no hole here/)).toBeVisible()
  await luna.getByRole("radio", { name: "Thicken" }).click()
  await expect(luna.getByText(/^There is no hole here/)).toBeHidden()
  await press(luna, /^Thicken by/)
  await expect(luna.getByText(/^Thickened by .* on each side$/)).toBeVisible()
  await luna.keyboard.press("ControlOrMeta+z")
  await expect(button(luna, /^Redo: thickened a place/)).toBeVisible()
  await expect(luna.getByText(/^Thickened by/)).toBeHidden()
  await press(luna, /^Redo: thickened a place/)
  await expect(luna.getByText(/^Thickened by .* on each side$/)).toBeVisible()
})

for (const [locale, words] of [
  ["en-GB", {
    ear: /^Thin part, .* long/,
    what: "Adds material only where it is thinner than 1.2\u00a0mm.",
    strengthen: "Strengthen here",
    byHand: /^Thicken by/,
    done: "Strengthened what was thinner than 1.2\u00a0mm",
  }],
  ["de-DE", {
    ear: /^Dünnes Teil, .* lang/,
    what: "Trägt nur dort Material auf, wo es dünner als 1,2\u00a0mm ist.",
    strengthen: "Hier verstärken",
    byHand: /^Um .* verdicken$/,
    done: "Verstärkt, was dünner als 1,2\u00a0mm war",
  }],
] as const) {
  for (const [device, use] of DEVICES) {
    test.describe(`a thin ear in ${locale} on ${device}`, () => {
      test.use({ ...use, locale })
      test("only gets material where it is thin", async ({ app, files }) => {
        const { page } = app
        app.run("new", "Luna", files.eared)
        await app.open("#/luna")
        await page.getByRole("listitem").getByRole("button", { name: words.ear }).click()
        await expect(page.getByText(words.what)).toBeVisible()
        // Whoever chooses another amount does it by hand, and everywhere in the area.
        const slider = page.getByRole("slider").nth(1)
        await slider.press("ArrowRight")
        await expect(button(page, words.byHand)).toBeVisible()
        await expect(page.getByText(words.what)).toBeHidden()
        await slider.press("ArrowLeft")
        await press(page, words.strengthen)
        await expect(page.getByText(words.done, { exact: true })).toBeVisible()
        await expect(page.getByRole("button", { name: words.ear })).toHaveCount(0)
      })
    })
  }
}

test("after a close look at a leg, the next step shows the base", async ({ luna }) => {
  const rings = luna.locator("main").getByRole("button", { name: /^Leg \d/ })
  /** How many of the four rings lie in the picture. */
  const inPicture = async () => {
    const { x, y, width, height } = (await luna.locator("main canvas").first().boundingBox())!
    const places = await rings.evaluateAll((all) => all.map((ring) => ring.getBoundingClientRect().toJSON()))
    return places.filter((at) => at.x > x && at.x < x + width && at.y > y && at.y < y + height).length
  }
  await press(luna, /^4 legs, /)
  await expect(rings).toHaveCount(4)
  expect(await inPicture()).toBe(4)
  await luna.locator("[data-problem]").first().click()
  // Still closer, to the back of the animal.
  const { x, y, width } = (await luna.locator("main canvas").first().boundingBox())!
  await luna.mouse.move(x + width / 2, y + 100)
  await expect(async () => {
    await luna.mouse.wheel(0, -200)
    expect(await inPicture()).toBe(0)
  }).toPass()
  await luna.keyboard.press("Escape")
  await press(luna, /^Base and name/)
  await expect(luna.getByLabel("Name on the base")).toBeVisible()
  await press(luna, /^Check and repair/)
  await expect(rings).toHaveCount(4)
  await expect.poll(inPicture).toBe(4)
})

test("after a look at the name, the last two steps show the whole figure", async ({ app, luna }) => {
  app.run("base", "luna", "--name", "Luna")
  await luna.emulateMedia({ reducedMotion: "reduce" })
  const { x, y, width, height } = (await luna.locator("main canvas").first().boundingBox())!
  // Without the buttons, which look different under the mouse.
  const clip = { x, y: y + 60, width, height: height - 120 }
  const picture = async () => (await luna.screenshot({ clip })).toString("base64")
  await press(luna, /^Base and name/)
  await expect(luna.getByLabel("Name on the base")).toBeVisible()
  await areLoaded(luna)
  const close = await picture()
  for (const step of [/^Colours/, /^Export/]) {
    await press(luna, step)
    await expect.poll(picture).not.toBe(close)
    const seen = await picture()
    // The button for that has nothing left to do.
    await press(luna, "Show all of it")
    await luna.waitForTimeout(300)
    expect((await picture()) === seen).toBe(true)
    await press(luna, /^Base and name/)
    await expect.poll(picture).toBe(close)
  }
})

test("an animal with short front legs stands on its feet, also after somebody has tipped it", async ({
  app,
  files,
}) => {
  const { page } = app
  app.run("new", "Shorty", files.short, files.photo)
  await app.open("#/shorty/base")
  await part(page, /^Stand/).click()
  const stands = page.getByText("All feet stand on the base.")
  await expect(stands).toBeVisible()
  await expect(page.getByText("Automatic", { exact: true })).toBeVisible()

  await number(page, "Depth").fill("1.6")
  await number(page, "Depth").press("Enter")
  await expect(button(page, "Back to automatic")).toBeVisible()

  // The words follow the slider. Only when the keys rest, one step comes of it.
  const slider = page.getByRole("slider", { name: "Tip lengthwise" })
  await slider.focus()
  const before = await valueOf(page, "Tip lengthwise")
  for (let i = 0; i < 9; i++) await page.keyboard.press("ArrowLeft")
  await expect(number(page, "Tip lengthwise")).toHaveValue(String(before - 9))
  await expect(page.getByText(/^2 feet hang in the air, up to .* above the base\.$/)).toBeVisible()
  await expect(canBePrinted(page, "Not passed")).toBeVisible()
  await expect(button(page, /^Undo: tipped/)).toBeVisible()
  await expect(part(page, /^Stand, 1 problem/)).toBeVisible()

  await press(page, "Set it on its feet")
  await expect(stands).toBeVisible()
  // What somebody has chosen besides stays.
  await expect(number(page, "Depth")).toHaveValue("1.6")
  await press(page, /^Undo/)
  await expect(page.getByText(/^2 feet hang in the air/)).toBeVisible()
  await press(page, "Back to automatic")
  await expect(stands).toBeVisible()
  await expect(number(page, "Depth")).toHaveValue("1")
})

test("after a restart of the engine, nothing is said about the feet that it hasn't found out", async ({
  app,
  files,
}) => {
  const { page } = app
  app.run("new", "Shorty", files.short)
  app.run("stop")
  await app.open("#/shorty/base")
  // The first question stays on its way, so that a hand is faster.
  let letGo = () => {}
  const held = new Promise<void>((resolve) => (letGo = resolve))
  await page.route("**/api/what-if", async (route) => {
    await held
    await route.continue()
  })
  await part(page, /^Stand/).click()
  const stands = page.getByText("All feet stand on the base.")
  await expect(stands).toBeVisible()
  await page.getByRole("slider", { name: "Tip lengthwise" }).focus()
  const slider = (await page.getByRole("slider", { name: "Tip lengthwise" }).locator("xpath=..").boundingBox())!
  await dragWith(page, [slider.x + slider.width / 2, slider.y + slider.height / 2], [-20, 0], async () => {
    await expect(page.getByText("Checking …", { exact: true })).toBeVisible()
    await expect(stands).toBeHidden()
    letGo()
    // Nothing has changed yet.
    await expect(page.getByText(/^2 feet hang in the air/)).toBeVisible()
    await expect(button(page, /^Undo: tipped/)).toHaveCount(0)
  })
  await expect(button(page, /^Undo: tipped/)).toBeVisible()
})

test("the base is pulled, typed, moved and automatic again", async ({ luna }) => {
  await press(luna, /^Base and name/)
  await part(luna, /^Base/).click()
  const [right, front, left] = await handles(luna)
  const long = await valueOf(luna, "Length")
  await dragWith(luna, right, [40, 0], async () => {
    // The page shows it at once, and nothing has changed yet.
    expect(await valueOf(luna, "Length")).toBeGreaterThan(long)
    await expect(button(luna, /^Undo: base .* long/)).toHaveCount(0)
  })
  await expect(button(luna, /^Undo: base .* long/)).toBeVisible()
  const longer = await valueOf(luna, "Length")
  expect(longer).toBeGreaterThan(long + 5)
  await number(luna, "Width").fill("61")
  await number(luna, "Width").press("Enter")
  await expect(button(luna, "Undo: base 61 mm wide")).toBeVisible()
  expect(await valueOf(luna, "Length")).toBe(longer)

  // In front of the feet, there is nothing but the base. Escape takes a pull back.
  const free = middle(middle(left, right), front)
  await luna.mouse.move(...free)
  await luna.mouse.down()
  await luna.mouse.move(free[0] - 300, free[1], { steps: 10 })
  await expect(part(luna, /^Base, /)).toBeVisible()
  await luna.keyboard.press("Escape")
  await luna.mouse.up()
  await expect(part(luna, /^Base$/)).toBeVisible()
  await expect(button(luna, "Undo: base 61 mm wide")).toBeVisible()
  await dragWith(luna, free, [-300, 0])
  await expect(button(luna, /^Undo: moved the base/)).toBeVisible()
  // Feet without a base under them don't stand.
  await part(luna, /^Stand/).click()
  await expect(luna.getByText("All feet stand on the base.")).toBeHidden()
  await expect(luna.getByText(/over the edge of the base/)).toBeVisible()
  await press(luna, "Make the base fit")
  await expect(luna.getByText("All feet stand on the base.")).toBeVisible()
  await part(luna, /^Base/).click()
  await expect(part(luna, /^Base$/)).toBeVisible()

  await press(luna, "Round")
  await expect(number(luna, "Diameter")).toBeVisible()
  await expect(number(luna, "Width")).toHaveCount(0)
})

test("the name goes where somebody pulls it, and over the edge it says so", async ({ luna }) => {
  await press(luna, /^Base and name/)
  await luna.getByLabel("Name on the base").fill("Luna")
  await press(luna, "Write")
  await expect(luna.getByText("Automatic", { exact: true })).toBeVisible()
  const over = luna.getByText(/^The name reaches .* over the edge\.$/)
  const [size, turn] = await handles(luna)
  await dragWith(luna, middle(size, turn), [0, 40], async () => {
    await expect(over).toBeVisible()
    await expect(button(luna, "Undo: name “Luna”")).toBeVisible()
  })
  await expect(button(luna, /^Undo: moved the name/)).toBeVisible()
  await press(luna, "Make the name fit")
  await expect(over).toBeHidden()
  await expect(part(luna, /^Name$/)).toBeVisible()

  // Larger, by its handle and by numbers.
  const high = await valueOf(luna, "Letter height")
  const [larger] = await handles(luna)
  await dragWith(luna, larger, [15, 0])
  await expect(button(luna, /^Undo: letters .* high/)).toBeVisible()
  expect(await valueOf(luna, "Letter height")).toBeGreaterThan(high)
  await number(luna, "Length").fill("18.04")
  await number(luna, "Length").press("Enter")
  await expect(number(luna, "Length")).toHaveValue("18")
  await number(luna, "Raised by").fill("9")
  await number(luna, "Raised by").press("Enter")
  await expect(luna.getByText(/^Raised by: from 0\.4.mm to 3.mm is possible/)).toBeVisible()
  await luna.keyboard.press("Escape")

  await press(luna, "Right edge")
  await expect(button(luna, "Right edge")).toHaveAttribute("aria-pressed", "true")
  await press(luna, "Exact place")
  await expect(number(luna, "Direction")).toHaveValue("90")
  // A click chooses the whole number, and what one types takes its place. 270° is the same as -90°.
  await number(luna, "Direction").click()
  await expect.poll(() => number(luna, "Direction").evaluate((it: HTMLInputElement) => it.selectionEnd)).toBe(2)
  await expect.poll(() => number(luna, "Direction").evaluate((it: HTMLInputElement) => it.selectionStart)).toBe(0)
  await luna.keyboard.type("270")
  await luna.keyboard.press("Enter")
  await expect(number(luna, "Direction")).toHaveValue("-90")
  await expect(luna.getByText(/has just changed/)).toHaveCount(0)
  await press(luna, "Back to automatic")
  await expect(button(luna, "Front edge")).toHaveAttribute("aria-pressed", "true")
})

/** Which part gets the colour. */
const piece = (page: Page, name: string) =>
  page.getByRole("group", { name: "What gets the colour" }).getByRole("button", { name })
const colour = (page: Page, name: string) =>
  page.getByRole("group", { name: "Or a certain colour" }).getByRole("button", { name, exact: true })

test("base and name get colours of their own, and the files have them", async ({ app, luna }) => {
  app.run("base", "luna", "--name", "Luna")
  const loaded: string[] = []
  luna.on("request", (request) => loaded.push(new URL(request.url()).pathname))
  await press(luna, /^Base and name/)
  await press(luna, "Next: Colours")
  await expect(button(luna, "Any one colour")).toHaveAttribute("aria-pressed", "true")
  await expect(luna.getByText("You choose the filament at the printer.")).toBeVisible()

  await piece(luna, "Name").click()
  await colour(luna, "Black").click()
  await expect(luna.getByText("1 any colour, 2 Black", { exact: true })).toBeVisible()
  await expect(luna.getByText(/^About \d filament changes: roughly \d+ minutes more\.$/)).toBeVisible()
  await expect(colour(luna, "Black, filament 2")).toHaveAttribute("aria-pressed", "true")
  await expect(button(luna, "Undo: name in black")).toBeVisible()
  const colours = () => loaded.filter((path) => path.includes("/colours/")).length
  await expect.poll(colours).toBe(1)
  loaded.length = 0
  await piece(luna, "Base").click()
  await colour(luna, "White").press("Enter")
  await expect(luna.getByText("1 any colour, 2 White, 3 Black", { exact: true })).toBeVisible()
  // The same colour again takes it away.
  await colour(luna, "White, filament 2").click()
  await expect(button(luna, "Like the figure")).toHaveAttribute("aria-pressed", "true")
  await press(luna, "Undo: base like the figure")
  await expect(button(luna, "Like the figure")).toHaveAttribute("aria-pressed", "false")
  // The shape was there already. Only what each point gets comes anew.
  await expect.poll(colours).toBeGreaterThan(1)
  expect(loaded.filter((path) => path.endsWith("/finished"))).toEqual([])

  // A click on the figure opens the part that lies there.
  // A click would stop the view on its way there.
  await luna.emulateMedia({ reducedMotion: "reduce" })
  await press(luna, "Side")
  await clickOnFigure(luna, 0.42)
  await expect(piece(luna, "Figure")).toHaveAttribute("aria-pressed", "true")

  await press(luna, "Next: Export")
  await expect(luna.getByText("1 any colour, 2 White, 3 Black")).toBeVisible()
  await expect(luna.getByText("with colours, for the slicer")).toBeVisible()
  await luna.getByRole("region", { name: "Export" }).getByRole("button", { name: "Export" }).click()
  await expect(luna.getByText(/^Exported: Today/)).toBeVisible()
  // Without its base, the figure has only one part left.
  app.run("base", "luna", "--shape", "none")
  await press(luna, /^Colours/)
  await expect(piece(luna, "Figure")).toHaveCount(0)
  await expect(button(luna, "Any one colour")).toBeVisible()
})

test("whoever says which filaments they have only sees these", async ({ app, luna }) => {
  app.run("base", "luna", "--name", "Luna")
  await press(luna, /^Colours/)
  await colour(luna, "Red").click()
  await expect(luna.getByRole("paragraph").filter({ hasText: /^Red$/ })).toBeVisible()
  await press(luna, "Which filaments do you have?")
  const all = luna.getByRole("group", { name: "Which filaments do you have?" }).getByRole("button")
  await expect(all).toHaveCount(16)
  await press(luna, "White")
  await press(luna, "Black")
  // The browser's own window for a colour can't be opened here.
  await luna.getByLabel("Another colour").evaluate((field: HTMLInputElement) => {
    field.value = "#1f4fd0"
    field.dispatchEvent(new Event("change", { bubbles: true }))
  })
  await expect(all).toHaveCount(17)
  await press(luna, "Done")
  const shown = luna.getByRole("group", { name: "Or a certain colour" }).getByRole("button")
  // The figure keeps its red.
  await expect(shown).toHaveCount(4)
  await expect(colour(luna, "Blue")).toBeVisible()
  await piece(luna, "Name").click()
  await colour(luna, "Blue").click()
  await expect(luna.getByText("1 Red, 2 Blue", { exact: true })).toBeVisible()

  await press(luna, "Which filaments do you have?")
  for (const name of ["White", "Black", "Blue"]) await all.and(button(luna, name)).last().click()
  await press(luna, "Done")
  await expect(shown).toHaveCount(17)
})

test("a 3D model with colours keeps them at a print service", async ({ app, page }) => {
  app.run("new", "Luna", app.save("Luna.ply", animalFromAi({ tail: true, isColoured: true })))
  app.run("base", "luna", "--name", "Luna")
  await app.open("#/luna/colours")
  const loaded: string[] = []
  page.on("request", (request) => loaded.push(new URL(request.url()).pathname))
  const luna = () => {
    const { chosen_colours, recipe } = JSON.parse(app.run("show", "luna", "--json")).data
    return [chosen_colours.figure, recipe.method]
  }
  const all = page.getByText("As in the 3D model, base light grey, name black", { exact: true })
  await press(page, "Full colour")
  await expect(all).toBeVisible()
  await expect(page.getByText("For a print service. Thin parts need more material there. Nothing is ordered.")).toBeVisible()
  await expect(button(page, "Which filaments do you have?")).toHaveCount(0)
  await expect.poll(() => loaded.filter((path) => path.endsWith("/fine")).length).toBe(1)

  // Colours and print method are one step, there and back.
  await press(page, "Undo: full colour")
  await expect(button(page, "Any one colour")).toHaveAttribute("aria-pressed", "true")
  expect(luna()).toEqual(["one", "filament-0.4"])
  app.run("set", "luna", "--method", "filament-0.2")
  await press(page, "Full colour")
  await expect(all).toBeVisible()
  await press(page, "A few filaments")
  await expect(page.getByRole("group", { name: "Filaments of the figure" })).toBeVisible()
  await expect(button(page, "Undo: a few filaments")).toBeVisible()
  expect(luna()).toEqual(["model", "filament-0.2"])
  await press(page, "Full colour")
  await expect(all).toBeVisible()
  await areLoaded(page)

  // The shape stays when the base gets another colour.
  loaded.length = 0
  await piece(page, "Base").click()
  await expect(button(page, "Automatic")).toHaveAttribute("aria-pressed", "true")
  await colour(page, "White").click()
  await expect(page.getByText("As in the 3D model, base white, name black", { exact: true })).toBeVisible()
  await expect.poll(() => loaded.filter((path) => path.includes("/colours/")).length).toBe(1)
  expect(loaded.filter((path) => /\/(fine|finished)$/.test(path))).toEqual([])
  // Whoever exports sooner hears that the figure has just changed: they haven't seen it yet.
  await areLoaded(page)

  await press(page, "Next: Export")
  await expect(button(page, /^Colours.*Full colour/)).toBeVisible()
  await expect(page.getByText("in full colour, for the print service")).toBeVisible()
  await page.getByRole("region", { name: "Export" }).getByRole("button", { name: "Export" }).click()
  await expect(page.getByText(/^Upload Luna\.zip to your print service/)).toBeVisible()
  expect(readdirSync(app.home("luna/export")).toSorted()).toEqual(["Luna.png", "Luna.stl", "Luna.zip"])

  // One colour for the figure ends it.
  await press(page, /^Colours/)
  await piece(page, "Figure").click()
  await press(page, "Any one colour")
  await expect(button(page, /^Undo: Filament, 0\.2 mm nozzle, one colour/)).toBeVisible()
  await expect(page.getByText("1 any colour, 2 White", { exact: true })).toBeVisible()
})

test("a 3D model without colours says why it gets only one", async ({ app, files, luna }) => {
  await press(luna, /^Colours/)
  await expect(luna.getByText("For more colours, the 3D model has to be made here.")).toBeVisible()
  for (const look of ["A few filaments", "Full colour"]) await expect(button(luna, look)).toBeDisabled()
  await expect(button(luna, "Any one colour")).toHaveAttribute("aria-pressed", "true")
  app.run("new", "Rex", files.whole)
  await luna.evaluate(() => (location.hash = "#/rex/colours"))
  await expect(luna.getByText("This 3D model has no colours of its own.")).toBeVisible()
  await expect(button(luna, "Full colour")).toBeDisabled()
})

test("a figure gets a few filaments, and each click changes them", async ({ app, page }) => {
  app.run("new", "Luna", app.save("Luna.ply", animalFromAi({ tail: true, isColoured: true })))
  app.run("base", "luna", "--name", "Luna")
  await app.open("#/luna/colours")
  await press(page, "A few filaments")
  const all = page.getByRole("group", { name: "Filaments of the figure" }).getByRole("button")
  const chosen = all.and(page.locator("[aria-pressed=true]"))
  const names = () => chosen.evaluateAll((them) => them.map((it) => it.getAttribute("aria-label")!.split(",")[0]).toSorted())
  await expect.poll(async () => (await names()).length).toBeGreaterThan(1)
  await areLoaded(page)
  const loaded: string[] = []
  page.on("request", (request) => loaded.push(new URL(request.url()).pathname))

  // Taking one out and putting others in counts from click to click, even if nobody waits.
  for (const name of await names()) await all.and(button(page, new RegExp(`^${name}(,|$)`))).click()
  await expect(button(page, "Undo: filaments chosen by the app")).toBeVisible()
  const suggested = await names()
  await all.and(button(page, /^Pink/)).click()
  await expect.poll(names).toEqual([...suggested, "Pink"].toSorted())
  // Nothing on this animal is pink, so the print doesn't need it.
  await expect(page.getByText("Chosen, but no area gets it: Pink.")).toBeVisible()
  while ((await chosen.count()) < 4) await all.and(page.locator("[aria-pressed=false]:enabled")).first().click()
  await expect(page.getByText(/^At most 4 colours on one figure, base and name included\./)).toBeVisible()
  await expect(all.and(page.locator(":disabled"))).toHaveCount(12)
  await expect(button(page, "Which filaments do you have?")).toBeVisible()
  await areLoaded(page)
  // The shape was there already.
  expect(loaded.filter((path) => /\/(fine|finished)$/.test(path))).toEqual([])

  // The base has the lightest one by itself, and can only get one of the four.
  await piece(page, "Base").click()
  await expect(button(page, "Lightest filament")).toHaveAttribute("aria-pressed", "true")
  await expect(page.getByRole("group", { name: "Or a certain colour" }).locator("button:disabled")).toHaveCount(12)
  await colour(page, "Pink").click()
  await expect(button(page, "Undo: base in pink")).toBeVisible()
  await expect(button(page, /^Pink, filament/)).toBeVisible()
  await press(page, "Next: Export")
  await expect(button(page, /^Colours.*\d colours/)).toBeVisible()
  await areLoaded(page)
  await page.getByRole("region", { name: "Export" }).getByRole("button", { name: "Export" }).click()
  await expect(page.getByText(/^Exported: Today/)).toBeVisible()
  expect(readdirSync(app.home("luna/export")).toSorted()).toEqual(["Luna.3mf", "Luna.png", "Luna.stl"])

  // What the person has is what the app chooses from.
  await press(page, /^Colours/)
  await press(page, "Undo: base in pink")
  await piece(page, "Figure").click()
  for (const name of await names()) await all.and(button(page, new RegExp(`^${name}(,|$)`))).click()
  await expect(button(page, "Undo: filaments chosen by the app")).toBeVisible()
  await press(page, "Which filaments do you have?")
  for (const name of ["White", "Black", "Orange"]) await button(page, name).click()
  await press(page, "Done")
  await expect(all).toHaveCount(3)
  await expect.poll(async () => (await names()).length).toBeGreaterThan(1)
})

test("a wrong colour is corrected where one clicks", async ({ app, page }) => {
  app.run("new", "Luna", app.save("Luna.ply", animalFromAi({ tail: true, isColoured: true })))
  app.run("base", "luna", "--name", "Luna")
  app.run("colours", "luna", "--figure", "model", "--filaments", "red,blue")
  await page.emulateMedia({ reducedMotion: "reduce" })
  await app.open("#/luna/colours")
  await expect(page.getByText("Wrong colour somewhere? Tap or click that place on the figure.")).toBeVisible()
  await areLoaded(page)
  await press(page, "Side")
  const loaded: string[] = []
  page.on("request", (request) => loaded.push(new URL(request.url()).pathname))
  await clickOnFigure(page)
  const [whole, here] = [button(page, "Whole area"), button(page, "Only here")]
  await expect(page.getByRole("heading", { name: "This place" })).toBeVisible()
  // Half of the animal is too much for a slip of the hand.
  await expect(here).toHaveAttribute("aria-pressed", "true")
  await button(page, /^Black/).click()
  await expect(button(page, "Undo: a place in black")).toBeVisible()
  await expect(button(page, /^Black, filament/)).toHaveAttribute("aria-pressed", "true")

  // Another size of the same dot is still one place.
  const places = () => {
    const { places }: { places: { size_mm: number | null }[] } = JSON.parse(app.run("show", "luna", "--json")).data.colours
    return places.map(({ size_mm }) => size_mm)
  }
  await number(page, "Size").fill("6")
  await number(page, "Size").press("Enter")
  await expect.poll(places).toEqual([6])
  await whole.click()
  await button(page, /^White/).click()
  await expect(button(page, "Undo: a place in white")).toBeVisible()
  await expect.poll(places).toEqual([null])
  expect(loaded.filter((path) => /\/(fine|finished)$/.test(path))).toEqual([])
  expect(loaded.filter((path) => path.endsWith("/markings/model"))).toHaveLength(1)

  // The colour of the place isn't one of the figure's, so another filament for the figure leaves it alone.
  await page.keyboard.press("Escape")
  const all = page.getByRole("group", { name: "Filaments of the figure" }).getByRole("button")
  await expect(all.and(button(page, /^White, filament/))).toHaveAttribute("aria-pressed", "false")
  await all.and(button(page, /^Green/)).click()
  await expect(button(page, "Undo: filaments: red, blue, green")).toBeVisible()
  await expect.poll(places).toEqual([null])
  // As one of the figure's, it takes the place along when it goes.
  await all.and(button(page, /^Green/)).click()
  await expect(button(page, "Undo: filaments: red, blue")).toBeVisible()
  await all.and(button(page, /^White/)).click()
  await expect(all.and(button(page, /^White/))).toHaveAttribute("aria-pressed", "true")
  await all.and(button(page, /^White/)).click()
  await expect.poll(places).toEqual([])
  await clickOnFigure(page)
  await expect(whole).toBeVisible()

  // A print service only prints dots, and a click on the base leads to its colour.
  app.run("set", "luna", "--method", "print-service")
  await expect(here).toHaveCount(0)
  await areLoaded(page)
  await clickOnFigure(page)
  await expect(page.getByRole("heading", { name: "This place" })).toBeVisible()
  await expect(here).toHaveCount(0)
  await button(page, /^Black/).click()
  await expect.poll(places).toEqual([1.5])
  await clickOnFigure(page, 0.72)
  await expect(piece(page, "Base")).toHaveAttribute("aria-pressed", "true")
})

test("colours from the photo, right away and later", async ({ app, files }) => {
  const { page } = app
  app.pretendAi()
  app.run("new", "Luna", files.photo)
  app.run("drafts", "--yes", "--no-open", "--project", "luna")
  await app.open("#/luna")
  await page.getByRole("radio", { name: "Draft 2" }).click()
  const wish = page.getByRole("switch", { name: "With colours" })
  await expect(wish).not.toBeChecked()
  await expect(page.getByText(/^Loads 3\.5\sGB once, then takes 1 to 3 minutes longer\. You can also/)).toBeVisible()
  await wish.click()
  app.hold()
  await press(page, "Finish draft 2")
  app.letGo()

  // The figure is there without them first, and everything can be done with it meanwhile.
  await expect(button(page, "Strengthen all 4 places")).toBeEnabled()
  await expect(button(page, "Undo: strengthened 4 places")).toHaveCount(0)
  await expect(button(page, "Undo: colours from the photo")).toBeVisible()
  const luna = () => JSON.parse(app.run("show", "luna", "--json")).data
  expect(luna().chosen_colours.figure).toEqual({ photo: 0 })

  // Filament prints them as well as a few can.
  await press(page, /^Colours/)
  await expect(page.getByText(/^1\s.*\s\d+\s%, 2\s.*\s\d+\s%$/)).toBeVisible()
  await expect(page.getByText(/^Soft fur turns into patches with few filaments\./)).toBeVisible()
  await press(page, "Full colour")
  await expect(page.getByText("As in the photo, base light grey", { exact: true })).toBeVisible()
  const guess = page.getByText(/^The photo shows \d+\s% of the figure, and the colours there are matched to it\. The other colours are a guess/)
  await expect(guess).toBeVisible()
  await areLoaded(page)
  await expect(number(page, "Brightness")).toHaveValue("100")
  await number(page, "Brightness").fill("150")
  await number(page, "Brightness").press("Enter")
  await expect(button(page, /^Undo: brightness 150\s%$/)).toBeVisible()
  await areLoaded(page)

  // The other side of the figure says that nobody has seen it.
  const beside = page.getByText("The photo doesn’t show this side. Its colours are a guess.")
  await button(page, "Side").click()
  await expect(beside).toHaveCount(0)
  const stage = page.getByRole("img", { name: "Luna" })
  for (let i = 0; i < 12; i++) await stage.press("ArrowLeft")
  await expect(beside).toBeVisible()
  await button(page, "Side").click()
  await expect(beside).toHaveCount(0)

  // The brightness is through. Else there would be two things to stop.
  await expect(button(page, "Next: Export")).toBeEnabled()
  // Other colours take as long. The figure stays as it is meanwhile, and one can stop.
  app.hold()
  await press(page, "Try other colours")
  await expect(page.getByText("Making the colours")).toBeVisible()
  // Wherever the person goes meanwhile, and the files so far have the colours from before.
  await piece(page, "Base").click()
  await expect(page.getByText("Making the colours")).toBeInViewport({ ratio: 1 })
  await expect(button(page, "Stop")).toBeInViewport({ ratio: 1 })
  await press(page, "Next: Export")
  await expect(button(page, /^Colours.*Making the colours/)).toBeVisible()
  await expect(page.getByText("The new colours aren’t there yet.")).toBeVisible()
  await press(page, /^Colours/)
  await expect(button(page, "Next: Export")).toBeEnabled()
  await page.reload()
  await expect(page.getByText("Making the colours")).toBeVisible()
  await press(page, "Stop")
  await expect(button(page, "Try other colours")).toBeVisible()
  await expect(page.getByText(/^(This was stopped|The app says)/)).toHaveCount(0)
  await press(page, "Try other colours")
  app.trouble("no_shape")
  app.letGo()
  await expect(page.getByText(/^The colours didn’t work out\. The figure stays as it is\./)).toBeVisible()
  app.trouble(null)
  await press(page, "Try other colours")
  await expect(button(page, "Undo: other colours")).toBeVisible()
  await expect(number(page, "Brightness")).toHaveValue("100")
  await press(page, "Next: Export")
  await expect(guess).toBeVisible()
  await expect(page.getByText("ZIP")).toBeVisible()

  // A figure that was finished without them gets them in step 4.
  await press(page, /^Photo and model/)
  await press(page, "Choose another draft")
  await page.getByRole("radio", { name: "Draft 1" }).click()
  await expect(wish).toBeChecked()
  await expect(page.getByText(/^Takes about 1 minute longer\. You can also do it later\.$/)).toBeVisible()
  await wish.click()
  await press(page, "Finish draft 1")
  await expect(button(page, "Undo: new 3D model, one colour")).toBeVisible()
  expect(luna().chosen_colours.figure).toBe("one")
  await press(page, /^Colours/)
  await expect(button(page, "Colour it from the photo")).toHaveCount(0)
  await press(page, "Full colour")
  await expect(page.getByText("Takes about 1 minute.", { exact: true })).toBeVisible()
  // The filled button leads to the colours that somebody has just chosen, and not past them.
  await expect(button(page, "Colour it from the photo")).toHaveClass(FILLED)
  await expect(button(page, "Next: Export")).not.toHaveClass(FILLED)
  // A look at what it takes changes nothing.
  await press(page, "Any one colour")
  await expect(button(page, "Next: Export")).toHaveClass(FILLED)
  await expect(button(page, "Colour it from the photo")).toHaveCount(0)
  expect(luna().chosen_colours.figure).toBe("one")
  await press(page, "Full colour")
  await press(page, "Colour it from the photo")
  await expect(button(page, "Undo: colours from the photo")).toBeVisible()
  await expect(guess).toBeVisible()

  // The next draft begins as the person had it last.
  await press(page, /^Photo and model/)
  await press(page, "Choose another draft")
  await page.getByRole("radio", { name: "Draft 3" }).click()
  await expect(wish).not.toBeChecked()
})

test("an agent chooses a colour, and its question names what gets printed", async ({ app, luna }) => {
  app.run("base", "luna", "--name", "Luna")
  await press(luna, /^Colours/)
  const agent = await app.agent()
  await agent("get_project", { project: "luna" })
  expect(await agent("set_colours", { project: "luna", name: "black" })).toContain("1 any colour")
  await expect(luna.getByText("1 any colour, 2 Black", { exact: true })).toBeVisible()
  const answer = agent("export", { project: "luna", open_in_slicer: false })
  const question = luna.getByRole("region", { name: /^Claude Code wants to export/ })
  await expect(question).toContainText("Colours: 1 any colour, 2 Black")
  await expect(question).toContainText(/name in black/i)
  await question.getByRole("button", { name: /^Export/ }).click()
  expect(await answer).toContain("Luna")
})

test.describe("in German on a small phone", () => {
  test.use({ ...PHONE, viewport: { width: 390, height: 664 }, locale: "de-DE" })
  test("all colours are seen without scrolling", async ({ app, luna }) => {
    app.run("base", "luna", "--name", "Luna")
    await button(luna, /^Farben/).tap()
    const all = luna.getByRole("group", { name: "Oder eine bestimmte Farbe" }).getByRole("button")
    await expect(all).toHaveCount(16)
    await areInSight(luna, all)
    await fitsFinger(luna)
  })
  test("the filaments of a figure, too", async ({ app, page }) => {
    app.run("new", "Luna", app.save("Luna.ply", animalFromAi({ tail: true, isColoured: true })))
    app.run("base", "luna", "--name", "Luna")
    await app.open("#/luna/colours")
    await button(page, "Wenige Filamente").tap()
    const all = page.getByRole("group", { name: "Filamente der Figur" }).getByRole("button")
    await expect(all).toHaveCount(16)
    await areInSight(page, all)
    await fitsFinger(page)
    // And those for one place on it.
    await areLoaded(page)
    await clickOnFigure(page)
    const place = page.getByRole("group", { name: /^Diese (Stelle|Fläche)$/ }).getByRole("button")
    await expect(place).toHaveCount(16)
    await areInSight(page, place)
    await fitsFinger(page)
  })
  test("colours in the making are in sight, and an agent's question says that they are a guess", async ({ app, files }) => {
    const { page } = app
    app.pretendAi()
    app.run("new", "Luna", files.photo)
    app.run("drafts", "--yes", "--no-open", "--project", "luna")
    app.run("finish", "2", "--project", "luna")
    await app.open("#/luna/colours")
    app.hold()
    await button(page, "Vollfarbe").tap()
    await expect(page.getByText(/^Für einen Druckdienst\. .* Bestellt wird nichts\.$/)).toBeInViewport({ ratio: 1 })
    const make = button(page, /^Nach dem Foto färben/)
    await expect(make).toBeInViewport({ ratio: 1 })
    await fitsFinger(page)
    await make.tap()
    await expect(button(page, "Vollfarbe")).toHaveAttribute("aria-pressed", "true")
    for (const part of ["Figur", "Sockel"]) {
      await page.getByRole("group", { name: "Was die Farbe bekommt" }).getByRole("button", { name: part }).tap()
      await expect(page.getByText("KI-Modell wird geladen")).toBeInViewport({ ratio: 1 })
      await expect(button(page, "Abbrechen")).toBeInViewport({ ratio: 1 })
    }
    await fitsFinger(page)
    await button(page, "Weiter: Exportieren").tap()
    await expect(page.getByText("Die neuen Farben sind noch nicht da.")).toBeInViewport({ ratio: 1 })
    app.letGo()
    await expect(button(page, "Rückgängig: Vollfarbe")).toBeAttached()
    const agent = await app.agent()
    await agent("get_project", { project: "luna" })
    const answer = agent("export", { project: "luna", open_in_slicer: false })
    const question = page.getByRole("region", { name: /^Claude Code möchte/ })
    await expect(question).toContainText(/Das Foto zeigt \d+\s% der Figur, und die Farben dort sind daran angeglichen\. Die übrigen Farben sind geraten/)
    await question.getByRole("button", { name: /^Export|xportieren$/ }).tap()
    expect(await answer).toContain("Luna")
  })
})

/** All colours lie wholly in the panel, in two rows of eight, and each is large enough for a finger. */
async function areInSight(page: Page, all: Locator) {
  const [panel, first, last] = await Promise.all(
    [page.locator(".more-below"), all.first(), all.last()].map(async (it) => (await it.boundingBox())!),
  )
  expect(first.y).toBeGreaterThanOrEqual(panel.y)
  expect(last.y + last.height).toBeLessThanOrEqual(panel.y + panel.height)
  expect(last.y - first.y).toBeCloseTo(44, 0)
  expect(first.width).toBeGreaterThanOrEqual(44)
}

test.describe("in German", () => {
  test.use({ locale: "de-DE" })
  test("the cut-out is corrected with the brush, and the name gets its umlaut", async ({ luna }) => {
    // Four legs are one line. A click unfolds them, and each leads to its tools and back.
    const leg = button(luna, /^Bein 2,2\smm$/)
    const row = luna.getByRole("listitem").filter({ has: leg }).last().getByRole("button")
    await expect(luna.getByText("Die 2,5 mm sind eine Faustregel.")).toBeVisible()
    await expect(leg).toHaveCount(4) // the rings
    await press(luna, /^4 Beine, 2,2 mm dick/)
    await expect(leg).toHaveCount(8)
    await row.press("Enter")
    await expect(button(luna, /^Um .* verdicken$/)).toBeVisible()
    // Only the chosen ring says how thick it is.
    await expect(luna.getByText("2,2 mm dick", { exact: true })).toHaveCount(1)
    await luna.keyboard.press("Escape")
    await expect(row).toBeFocused()
    await press(luna, "Foto")
    await press(luna, "Umriss korrigieren")
    await press(luna, "Wegnehmen")
    await paint(luna, /^Foto zum Bemalen/)
    await press(luna, "Diesen Umriss verwenden")
    await expect(button(luna, /^Passt sie zum Foto\?.*Weicht ab: .* zu viel$/)).toBeVisible()

    await press(luna, /^Sockel und Name/)
    await luna.getByLabel("Name auf dem Sockel").fill("Jürgen")
    await press(luna, "Schreiben")
    await expect(button(luna, "Rückgängig: Name „Jürgen“")).toBeVisible()
  })
})

/** Nothing lies off to the side, and a finger hits everything. */
async function fitsFinger(page: Page) {
  const all = page.getByRole("button").or(page.getByRole("textbox")).or(page.getByRole("combobox"))
  const places = await all.evaluateAll((them) =>
    them.map((it) => ({ ...it.getBoundingClientRect().toJSON(), name: it.outerHTML.slice(0, 200) })),
  )
  for (const { x, right, width, height, name } of places) {
    // The rings on the figure have no size of their own.
    if (width === 0) continue
    expect(x, name).toBeGreaterThanOrEqual(0)
    expect(right, name).toBeLessThanOrEqual(390)
    expect(height, name).toBeGreaterThanOrEqual(40)
  }
}

for (const height of [844, 664]) {
  test.describe(`on a phone, ${height} high`, () => {
    test.use({ ...PHONE, viewport: { width: 390, height } })
    test("every step shows the figure above its tools", async ({ luna }) => {
      const figure = luna.locator("main canvas").first()
      const steps = [
        [/^Photo and model/, "Next: Check and repair"],
        [/^Check and repair/, "Strengthen all 4 places"],
        [/^Base and name/, "Next: Colours"],
        [/^Colours/, "Next: Export"],
        [/^Export/, "Export"],
      ] as const
      for (const [step, next] of steps) {
        const title = button(luna, step).first()
        await title.tap()
        await expect(title).toHaveAttribute("aria-expanded", "true")
        await expect(button(luna, next).last()).toBeInViewport({ ratio: 1 })
        const [above, below] = [(await figure.boundingBox())!, (await title.boundingBox())!]
        expect(above.y + above.height).toBeLessThanOrEqual(below.y)
        expect(above).toMatchObject({ x: 0, width: 390 })
        await fitsFinger(luna)
        if (next !== "Next: Colours") continue
        for (const name of [/^Stand/, /^Base/]) {
          await part(luna, name).tap()
          await expect(part(luna, name)).toHaveAttribute("aria-pressed", "true")
          await fitsFinger(luna)
        }
      }
    })
  })
}

test.describe("with fingers", () => {
  test.use(PHONE)
  test("two of them zoom, a tap opens the tools, and one paints", async ({ luna }) => {
    await expect(button(luna, "Strengthen all 4 places")).toBeVisible()
    const rings = luna.locator("main").getByRole("button", { name: /^Leg \d/ })
    const apart = async () => {
      const at = await rings.evaluateAll((all) => all.map((ring) => ring.getBoundingClientRect().x))
      return Math.max(...at) - Math.min(...at)
    }
    await expect(rings).toHaveCount(4)
    const [x, y] = [195, 230]
    const before = await apart()
    await pull(luna, [[x - 20, y], [x - 50, y]], [[x + 20, y], [x + 50, y]]) // prettier-ignore
    await expect.poll(apart).toBeGreaterThan(1.8 * before)
    await button(luna, "Show all of it").tap()
    await expect.poll(apart).toBeLessThan(1.1 * before)

    await luna.touchscreen.tap(x, y)
    await expect(luna.getByRole("heading", { name: /^This place, .* high$/ })).toBeInViewport()
    await button(luna, "Back to the list").tap()

    await button(luna, "Photo").tap()
    await button(luna, "Correct the outline").tap()
    const photo = luna.getByRole("img", { name: /^Photo to paint on/ })
    await expect(photo).toBeVisible()
    await button(luna, "Take away").tap()
    // Two fingers don't paint.
    await pull(luna, [[x - 20, y], [x - 60, y]], [[x + 20, y], [x + 60, y]]) // prettier-ignore
    await expect(button(luna, "Undo stroke")).toBeDisabled()
    await button(luna, "Show all of the photo").last().tap()
    const box = (await photo.boundingBox())!
    const [from, to] = [0.3, 0.7].map((share): Point => [box.x + share * box.width, box.y + 0.48 * box.height])
    await pull(luna, [from, to])
    await expect(button(luna, "Undo stroke")).toBeEnabled()
    await button(luna, "Use this outline").tap()
    await expect(button(luna, /^Does it match the photo\?.*Differs: .* too much/)).toBeVisible()
  })
  test("one of them tips the figure, and pulls the base and the name", async ({ app, luna }) => {
    app.run("base", "luna", "--name", "Luna")
    await button(luna, /^Base and name/).tap()
    await part(luna, /^Stand/).tap()
    const slider = (await luna.getByRole("slider", { name: "Tip lengthwise" }).locator("xpath=..").boundingBox())!
    const from: Point = [slider.x + slider.width / 2, slider.y + slider.height / 2]
    await pull(luna, [from, [from[0] + 30, from[1]]])
    await expect(luna.getByText(/^2 feet hang in the air/)).toBeVisible()
    await button(luna, "Set it on its feet").tap()
    await expect(luna.getByText("All feet stand on the base.")).toBeVisible()
    // Whoever swipes over a slider scrolls, even if the finger isn't quite straight.
    const undo = await button(luna, /^Undo: /).getAttribute("aria-label")
    const tip = await number(luna, "Tip lengthwise").inputValue()
    for (const x of [from[0], from[0] + 40]) {
      await pull(luna, [[x, from[1]], [x + 12, from[1] - 80]]) // prettier-ignore
      await expect(number(luna, "Tip lengthwise")).toHaveValue(tip)
      await expect(luna.getByText("All feet stand on the base.")).toBeVisible()
      await expect(button(luna, undo!)).toBeVisible()
    }
    // The keys for numbers on an iPhone have no minus.
    await expect(number(luna, "Tip lengthwise")).toHaveAttribute("inputmode", "text")
    await expect(number(luna, "Depth")).toHaveAttribute("inputmode", "decimal")

    await part(luna, /^Base/).tap()
    const long = await valueOf(luna, "Length")
    const [right] = await handles(luna)
    await pull(luna, [right, [right[0] + 25, right[1]]])
    await expect(button(luna, /^Undo: base .* long/)).toBeVisible()
    expect(await valueOf(luna, "Length")).toBeGreaterThan(long)

    await part(luna, /^Name/).tap()
    const [size, turn] = await handles(luna)
    const name = middle(size, turn)
    // A second finger zooms, and the name stays.
    await pull(luna, [name, [name[0] - 20, name[1]]], [[name[0] + 60, 120], [name[0] + 90, 110]]) // prettier-ignore
    await expect(button(luna, /^Undo: base .* long/)).toBeVisible()
    await part(luna, /^Name/).tap()
    const [, again] = await handles(luna)
    await pull(luna, [again, [again[0], again[1] - 40]])
    await expect(button(luna, /^Undo: .*turned the name/)).toBeVisible()
  })
})
