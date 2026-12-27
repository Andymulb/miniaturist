import { readFileSync } from "node:fs"

import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { defineConfig } from "vite"

/** The version of the program, for the small menu. */
const [, version] = readFileSync(import.meta.dirname + "/../Cargo.toml", "utf8").match(/^version = "(.+)"/m)!

/** `MINIATURIST_HOME=<folder> npm run dev` works with the engine that runs for this folder. */
function engine() {
  const home = process.env.MINIATURIST_HOME
  if (!home) return undefined
  const { address, key } = JSON.parse(readFileSync(home + "/.engine.json", "utf8"))
  // The engine only answers its own pages.
  return {
    "/api": { target: address, changeOrigin: true, headers: { Origin: address, Authorization: `Bearer ${key}` } },
  }
}

export default defineConfig(({ mode }) => ({
  plugins: [react(), tailwindcss()],
  define: { APP_VERSION: JSON.stringify(version) },
  // Tests and the build need no engine.
  // Two typefaces lie beside the Rust code that writes with them.
  server: { proxy: mode === "development" ? engine() : undefined, fs: { allow: [".", "../assets/fonts"] } },
  resolve: { alias: { "@": import.meta.dirname + "/src" } },
  build: {
    // Nothing as "data:" in the page: the engine's Content-Security-Policy forbids it.
    assetsInlineLimit: 0,
    chunkSizeWarningLimit: 1500,
    license: { fileName: "licenses/libraries.md" },
  },
}))
