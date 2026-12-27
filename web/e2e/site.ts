/** Clicks through the finished project page, as GitHub would serve it. It needs no engine. */
import { join } from "node:path"

import { expect, test, type Page } from "@playwright/test"
import { build, preview, type PreviewServer } from "vite"

const configFile = join(import.meta.dirname, "../site.config.ts")
const STEPS = ["photo", "model", "compare", "repair", "base", "colours"]
let server: PreviewServer
let address: string

// One page for all of these tests.
test.describe.configure({ mode: "serial" })

test.beforeAll(async () => {
  await build({ configFile, logLevel: "error" })
  server = await preview({ configFile, preview: { port: 0 } })
  address = server.resolvedUrls!.local[0]
})
test.afterAll(() => server.close())

/** How much of the figure's room is nearly black or has a colour of its own, in percent. A grey figure only has dark letters. */
async function colourful(page: Page): Promise<number> {
  const picture = (await page.locator(".stage").screenshot()).toString("base64")
  return page.evaluate(async (picture) => {
    const image = new Image()
    image.src = `data:image/png;base64,${picture}`
    await image.decode()
    const [width, height] = [image.width, image.height]
    const canvas = Object.assign(document.createElement("canvas"), { width, height })
    const context = canvas.getContext("2d")!
    context.drawImage(image, 0, 0)
    const { data } = context.getImageData(0, 0, width, height)
    let found = 0
    for (let i = 0; i < data.length; i += 4) {
      const [low, , high] = [data[i], data[i + 1], data[i + 2]].toSorted((a, b) => a - b)
      if (high < 60 || high - low > 45) found++
    }
    return (100 * found) / (width * height)
  }, picture)
}

test("a figure is grey wherever it has no colours", async ({ page }) => {
  await page.goto(address)
  const step = async (name: string) => {
    await page.locator(`[data-step=${name}] h3 button`).click()
    await expect(page.locator(`.example[data-at=${name}][data-state=ready]`)).toBeVisible()
  }
  for (const look of ["full", "few"]) {
    for (const next of ["one", "model", "repair", "base"]) {
      await step("colours")
      await page.locator(`[name=look][value=${look}]`).check()
      await expect.poll(() => colourful(page), look).toBeGreaterThan(5)
      if (next === "one") await page.locator("[name=look][value=one]").check()
      else await step(next)
      await expect.poll(() => colourful(page), `${next} after ${look}`).toBeLessThan(3)
    }
  }
})

test("the photo fills its room, also if that gets its size late", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto(address)
  await expect(page.locator(".example[data-state=ready]")).toBeVisible()
  const width = () => page.locator(".stage img").evaluate((image) => image.getBoundingClientRect().width)
  await expect.poll(width).toBeGreaterThan(600)
  // As in Safari, where the styles can come after the script.
  await page.locator(".example").evaluate((example) => (example.style.display = "none"))
  await page.locator("[data-step=model] h3 button").dispatchEvent("click")
  await page.locator("[data-step=photo] h3 button").dispatchEvent("click")
  await page.setViewportSize({ width: 1080, height: 900 })
  await page.locator(".example").evaluate((example) => (example.style.display = ""))
  const room = await page.locator(".stage").evaluate((stage) => stage.clientWidth)
  await expect.poll(width).toBeCloseTo(room - 64, 0)
})

for (const path of ["", "de/"]) {
  test(`every step fits a narrow phone (/${path})`, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 })
    await page.goto(address + path)
    for (const step of STEPS) {
      await page.locator(`[data-step=${step}] h3 button`).click()
      await expect(page.locator(`.example[data-at=${step}][data-state=ready]`)).toBeVisible()
      expect(await page.evaluate(() => document.documentElement.scrollWidth), step).toBe(320)
    }
  })
}

for (const { path, width, height } of [
  { path: "", width: 1440, height: 900 },
  { path: "de/", width: 390, height: 844 },
]) {
  test(`the example can be clicked through at ${width} px (/${path})`, async ({ page }) => {
    const wrong: string[] = []
    page.on("console", (message) => message.type() === "error" && wrong.push(message.text()))
    page.on("pageerror", (error) => wrong.push(error.message))
    page.on("request", (request) => {
      const url = request.url()
      if (!/^(data|blob):/.test(url) && !url.startsWith(address)) wrong.push(url)
    })
    await page.setViewportSize({ width, height })
    await page.goto(address + path)

    const example = page.locator(".example")
    const isThere = (step: string) => expect(example.and(page.locator(`[data-at=${step}][data-state=ready]`))).toBeVisible()
    await isThere("photo")
    for (const next of STEPS.slice(1)) {
      await example.locator(`[data-go=${next}]`).click()
      await isThere(next)
      await expect(example.locator(`[data-step=${next}] h3 button`)).toBeFocused()

      if (next === "model") {
        await expect(page.locator(".note")).toBeHidden()
        await example.locator("[data-side=back]").click()
        await expect(page.locator(".note")).toBeVisible()
      }
      if (next === "repair") {
        await expect(page.locator(".ring")).toHaveCount(2)
        await page.locator("#strengthen").click()
        await expect(page.locator(".ring")).toHaveCount(0)
        await expect(page.locator("#take-back")).toBeFocused()
      }
    }
    for (const look of ["few", "one", "full"]) {
      await page.locator(`[name=look][value=${look}]`).check()
      await expect(page.locator(`.with-${look}`)).toBeVisible()
      await isThere("colours")
    }
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width)
    expect(wrong).toEqual([])
  })
}

test("without JavaScript, pictures tell the story", async ({ browser }) => {
  const page = await browser.newPage({ javaScriptEnabled: false })
  await page.goto(address)
  await expect(page.locator(".still")).toHaveCount(7)
  for (const picture of await page.locator(".still").all()) {
    await picture.scrollIntoViewIfNeeded()
    await expect(picture).toBeVisible()
    await expect.poll(() => picture.evaluate((image: HTMLImageElement) => image.naturalWidth)).toBeGreaterThan(1000)
  }
  await expect(page.locator(".room")).toBeHidden()
  await expect(page.getByRole("button")).toHaveCount(0)
})
