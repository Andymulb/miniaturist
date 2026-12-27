import { existsSync, readFileSync, writeFileSync } from "node:fs"
import { join } from "node:path"

import { defineConfig, type Plugin } from "vite"

const SITE = join(import.meta.dirname, "../site")

/** Nothing on the page may come from another server, and it sends nothing anywhere. */
const POLICY =
  "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; media-src 'self'; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'"

/** Who is responsible for the page. This file isn't part of the repository, so that no address stays in its history. */
const NOTICE = join(SITE, "../private/legal-notice.txt")

/** Puts lines such as `NAME=...` into the gaps of the legal notice. `scripts/page.sh` stops if one stays open. */
function fillGaps(html: string): string {
  if (!existsSync(NOTICE)) return html
  const lines = readFileSync(NOTICE, "utf8").split("\n")
  const known = new Map(lines.map((line) => [line.split("=")[0].trim(), line.slice(line.indexOf("=") + 1).trim()]))
  const plain = (text: string) => text.replace(/[&<>]/g, (sign) => `&#${sign.charCodeAt(0)};`)
  return html.replace(/<mark>\[\[(\w+)\]\]<\/mark>/g, (gap, name) => plain(known.get(name) ?? "") || gap)
}

/** What only the finished page needs: the rule about other servers, the legal notice, and the licences of its parts. */
function finish(): Plugin {
  return {
    name: "finish",
    apply: "build",
    transformIndexHtml: (html) => ({
      html: fillGaps(html),
      tags: [{ tag: "meta", attrs: { "http-equiv": "Content-Security-Policy", content: POLICY }, injectTo: "head-prepend" }],
    }),
    closeBundle() {
      const libraries = readFileSync(join(SITE, "dist/licences.txt"), "utf8")
      const rubik = readFileSync(join(SITE, "../assets/fonts/rubik/OFL.txt"), "utf8")
      const own = "Miniaturist, https://github.com/Andymulb/miniaturist, Apache License 2.0. Its name and logo are not part of it.\nThe photos, the figures made from them and the films are not part of it either. Their licences are in its README, under \"Licence and pictures\".\n"
      writeFileSync(join(SITE, "dist/licences.txt"), `${own}\n${libraries}\n## The typeface Rubik\n\n${rubik}`)
    },
  }
}

/** The project page in `../site`. `npm run site` writes it to `../site/dist`, for any folder of any server. */
export default defineConfig({
  root: SITE,
  base: "./",
  cacheDir: join(import.meta.dirname, "node_modules/.vite-site"),
  plugins: [finish()],
  resolve: { alias: { "@": join(import.meta.dirname, "src") } },
  server: { fs: { allow: [".."] } },
  build: {
    emptyOutDir: true,
    assetsInlineLimit: 0,
    chunkSizeWarningLimit: 800,
    license: { fileName: "licences.txt" },
    rolldownOptions: { input: ["index.html", "de/index.html", "legal.html"].map((page) => join(SITE, page)) },
  },
})
