import { useSyncExternalStore } from "react"

export const STEPS = ["files", "repair", "base", "colours", "export"] as const
export type Step = (typeof STEPS)[number]

/** The choice of a draft for a figure that has a 3D model already. It isn't a step. */
export const DRAFTS = "drafts"
const PLACES = [...STEPS, DRAFTS] as const

/** Where the page is: "#/rex/repair", or "#work=5f3a" for the question of an agent. */
export interface Address {
  project: string | null
  step: Step | typeof DRAFTS | null
  /** Id of work that somebody has to answer. */
  work: string | null
  /** Lets this page in, once. */
  ticket: string | null
}

export function parseAddress(hash: string): Address {
  const text = hash.replace(/^#/, "")
  if (!text.startsWith("/")) {
    const parts = new URLSearchParams(text)
    return { project: null, step: null, work: parts.get("work"), ticket: parts.get("ticket") }
  }
  const [project = "", step = ""] = text.slice(1).split("/")
  return { project: project || null, step: PLACES.find((it) => it === step) ?? null, work: null, ticket: null }
}

export const addressOf = (project?: string, step?: Address["step"]) => `#/${[project, step].filter(Boolean).join("/")}`

/** Goes to another place in the app. With `replace`, "Back" in the browser doesn't lead to the present one. */
export function go(to: string, replace = false) {
  if (replace) history.replaceState(null, "", to)
  else history.pushState(null, "", to)
  window.dispatchEvent(new HashChangeEvent("hashchange"))
}

const listen = (listener: () => void) => {
  window.addEventListener("hashchange", listener)
  window.addEventListener("popstate", listener)
  return () => {
    window.removeEventListener("hashchange", listener)
    window.removeEventListener("popstate", listener)
  }
}

let last = { hash: "", address: parseAddress("") }
export const useAddress = (): Address =>
  useSyncExternalStore(listen, () => {
    if (location.hash !== last.hash) last = { hash: location.hash, address: parseAddress(location.hash) }
    return last.address
  })
