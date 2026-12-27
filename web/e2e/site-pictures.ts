/**
 * Draws the pictures of the project page with the page itself: one for each step, for browsers without 3D, and the one
 * that shows up where somebody shares a link. `npm run site:pictures`, after a new example or a new look.
 */
import { readFileSync } from "node:fs"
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

const bare = ".under, .note, .result { display: none !important }"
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

// The photo beside what the app shows. The words keep anybody from taking a picture of the screen for a print.
const page = await browser.newPage({ viewport: { width: 1280, height: 640 }, colorScheme: "light" })
await page.goto(server.resolvedUrls!.local[0])
const three = `data:image/jpeg;base64,${readFileSync(join(SITE, "../assets/pictures/penguin.jpg"), "base64")}`
await page.evaluate((three) => {
  const logo = document.querySelector(".bar svg")!.outerHTML
  document.body.innerHTML = `<img src="${three}" alt="">
    ${["Photo", "Made by AI, on the screen", "The same in 3 filaments"].map((it) => `<b>${it}</b>`).join("")}
    <h1>Turn one photo into a 3D figure to print</h1><p>On your own Mac. Free and open source.</p>
    <div class="name">${logo} Miniaturist</div>
    <small>Photo: Gordon Leggett / Wikimedia Commons, CC BY-SA 4.0. This picture: same licence.</small>`
}, three)
await page.addStyleTag({
  content: `body { position: relative; margin: 0; padding: 0; height: 640px; overflow: hidden }
    img { display: block; width: 1280px; height: 427px }
    b { position: absolute; top: 371px; padding: 4px 12px; border-radius: 8px; font-size: 28px; font-weight: 500; background: var(--background) }
    b:nth-of-type(1) { left: 16px } b:nth-of-type(2) { left: 443px } b:nth-of-type(3) { left: 869px }
    h1 { position: absolute; left: 48px; top: 462px; font-size: 42px } p { position: absolute; left: 48px; top: 529px; font-size: 27px }
    .name { position: absolute; right: 48px; top: 486px; font-size: 32px; display: flex; align-items: center; gap: 14px } .name svg { width: 52px; height: 52px }
    small { position: absolute; left: 48px; top: 604px; font-size: 16px; color: var(--muted-foreground) }`,
})
await page.evaluate(() => document.fonts.ready)
await page.waitForTimeout(500)
await page.screenshot({ path: join(SITE, "public/share.jpg"), type: "jpeg", quality: 88 })

await browser.close()
await server.close()
