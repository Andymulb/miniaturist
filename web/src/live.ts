import { useSyncExternalStore } from "react"

import { askNow, keyNow, onLostKey } from "@/api"
import type { Now } from "@/engine"

/** How the page and the engine stand to each other. */
export interface Live {
  state:
    | "connecting"
    | "on"
    /** The program has ended, or never ran. */
    | "ended"
    /** The engine runs but doesn't know this page. */
    | "no_key"
  /** The latest news; still there after the engine has ended. */
  now: Now | null
  /** This page is on another computer than the program. */
  isRemote: boolean
}

/** So long nobody mentions that the engine is gone: after an update it is back at once. */
const GRACE = 3000
const PAUSE = 700
/** The engine answers after a minute at the latest. A computer that falls asleep doesn't hang up. */
const LONGEST_ANSWER = 70_000

let live: Live = { state: "connecting", now: null, isRemote: false }
const listeners = new Set<() => void>()
const set = (change: Partial<Live>) => {
  live = { ...live, ...change }
  for (const listener of listeners) listener()
}
const listen = (listener: () => void) => {
  listeners.add(listener)
  return () => void listeners.delete(listener)
}

export const liveNow = (): Live => live
export const useLive = () => useSyncExternalStore(listen, liveNow)

let kept = 0
let isOutdated = false
/** Keeps the page as it is while something isn't saved, such as strokes of the brush. Returns how to let go again. */
export function keepPage(): () => void {
  kept++
  return () => {
    kept--
    if (isOutdated && kept === 0) location.reload()
  }
}

const isShown = () => document.visibilityState === "visible"

/** Waits for an event after which something is true. */
const until = (target: EventTarget, event: string, isTrue: () => boolean) =>
  new Promise<void>((resolve) => {
    const listener = () => {
      if (!isTrue()) return
      target.removeEventListener(event, listener)
      resolve()
    }
    target.addEventListener(event, listener)
  })

/** Asks for news as long as the page is open. While nobody sees the page it is quiet, so that the engine can rest. */
export async function follow() {
  let seen = 0
  let lastAnswer = Date.now()
  let key: string | null = null
  onLostKey((isRemote) => {
    key = keyNow()
    set({ state: "no_key", isRemote })
  })
  for (;;) {
    if (live.state === "no_key") {
      // Another tab gets a key when somebody opens the app from the terminal. It counts for this one too. On another
      // computer, somebody types the password.
      await until(window, "storage", () => keyNow() !== key)
      set({ state: "connecting" })
    }
    if (!isShown()) await until(document, "visibilitychange", isShown)
    const stop = new AbortController()
    const hide = () => stop.abort()
    document.addEventListener("visibilitychange", hide)
    const limit = setTimeout(hide, LONGEST_ANSWER)
    try {
      const now = await askNow(seen, stop.signal)
      if (live.now && now.version !== live.now.version) {
        isOutdated = true
        if (kept === 0) return location.reload()
      }
      seen = now.seen
      lastAnswer = Date.now()
      set({ state: "on", now, isRemote: now.is_remote })
    } catch {
      // The address in the network may change meanwhile. So it asks for everything afterwards, new or not.
      if (!isShown()) [lastAnswer, seen] = [Date.now(), 0]
      else if (live.state !== "no_key") {
        seen = 0
        if (Date.now() - lastAnswer > GRACE) set({ state: "ended" })
        await new Promise((resolve) => setTimeout(resolve, PAUSE))
      }
    } finally {
      clearTimeout(limit)
      document.removeEventListener("visibilitychange", hide)
    }
  }
}
