/**
 * Draws the pictures of the project page with the page itself: one for each step, for browsers without 3D, and the one
 * that shows up where somebody shares a link. `npm run site:pictures`, after a new example or a new look.
 */
import { join } from "node:path"

import { chromium } from "@playwright/test"
import { createServer } from "vite"

const SITE = join(import.meta.dirname, "../../site")
const server = await createServer({ configFile: join(import.meta.dirname, "../site.config.ts"), logLevel: "error" })
await server.listen()
const browser = await chromium.launch({ args: ["--use-angle=metal"] })

async function open(path: string, height: number, look: string) {
  const page = await browser.newPage({ viewport: { width: 1200, height }, colorScheme: "light" })
  await page.goto(server.resolvedUrls!.local[0] + path)
  await page.addStyleTag({ content: `.example .room { position: fixed; inset: 0; z-index: 9; border: 0 } ${look}` })
  await page.waitForSelector("[data-state=ready]")
  const step = async (name: string, choice?: string) => {
    await page.locator(`[data-step=${name}] h3 button`).dispatchEvent("click")
    if (choice) await page.locator(`[value=${choice}]`).dispatchEvent("click")
    // Long enough to load and to turn there.
    await page.waitForTimeout(2500)
    await page.waitForSelector("[data-state=ready]")
  }
  return { page, step }
}

const bare = ".under, .note { display: none !important }"
for (const [path, language] of [["", "en"], ["de/", "de"]]) {
  const { page, step } = await open(path, 800, bare)
  const draw = async (file: string) =>
    page.screenshot({ path: join(SITE, `example/${file}.jpg`), type: "jpeg", quality: 78 })
  if (language === "en") await draw("lines")
  await step("repair")
  await draw(`repair-${language}`)
  if (language === "de") continue
  for (const name of ["model", "compare", "base"]) {
    await step(name)
    await draw(name)
  }
  for (const look of ["few", "full"]) {
    await step("colours", look)
    await draw(look)
  }
}

const { page, step } = await open("", 630, `${bare} .example .room { left: 430px }
  .example h2, .steps, .source, .more { visibility: hidden }
  .bar { position: fixed; z-index: 10; left: 20px; top: 190px } .bar nav { display: none }
  .bar .name { font-size: 40px; gap: 18px } .bar .name svg { width: 40px; height: 40px }
  .hero { position: fixed; z-index: 10; left: 40px; top: 260px; width: 370px; display: block }
  .hero h1, .hero .links { display: none } .hero p { font-size: 26px; line-height: 1.4 }`)
await step("colours", "full")
await page.screenshot({ path: join(SITE, "public/share.jpg"), type: "jpeg", quality: 82 })

await browser.close()
await server.close()
