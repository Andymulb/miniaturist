import { beforeEach, expect, test, vi } from "vitest"

/** What the engine answers next. Without anything left, it keeps the page waiting. */
let replies: (() => Response)[] = []
let asked: string[] = []
let key = "old"
const reload = vi.fn()

const news =
  (change: object = {}) =>
  () =>
    Response.json({ changes: 1, seen: 7, version: "1", works: [], ...change })
const gone = () => {
  throw new TypeError("Failed to fetch")
}
const unknown = () => new Response(null, { status: 401 })

beforeEach(() => {
  vi.resetModules()
  vi.useFakeTimers()
  vi.stubGlobal("window", new EventTarget())
  vi.stubGlobal("document", Object.assign(new EventTarget(), { visibilityState: "visible" }))
  vi.stubGlobal("location", { reload })
  vi.stubGlobal("localStorage", { getItem: () => key })
  vi.stubGlobal("fetch", async (path: string, { signal }: RequestInit) => {
    asked.push(path)
    const reply = replies.shift()
    if (reply) return reply()
    return new Promise((_, reject) => signal!.addEventListener("abort", () => reject(signal!.reason)))
  })
  ;[replies, asked, key] = [[], [], "old"]
  reload.mockClear()
})

/** Begins with these answers of the engine. */
async function begin(...first: typeof replies) {
  replies = first
  const live = await import("./live")
  void live.follow()
  await vi.advanceTimersByTimeAsync(0)
  return live
}

test("a short break isn't worth a word, a long one is", async () => {
  const { liveNow } = await begin(news(), gone, gone, news({ changes: 2 }))
  expect(liveNow().state).toBe("on")
  await vi.advanceTimersByTimeAsync(2000)
  expect(liveNow()).toMatchObject({ state: "on", now: { changes: 2 } })

  const { liveNow: later } = await begin(news(), ...Array(6).fill(gone))
  await vi.advanceTimersByTimeAsync(4000)
  // What was known last stays on the page.
  expect(later()).toMatchObject({ state: "ended", now: { changes: 1 } })
  replies = [news({ changes: 3 })]
  await vi.advanceTimersByTimeAsync(1000)
  expect(later()).toMatchObject({ state: "on", now: { changes: 3 } })
  // The next engine counts from the beginning.
  expect(asked.at(-2)).toBe("/api/now?seen=0")
})

test("a computer that falls asleep doesn't hang up, and the page notices", async () => {
  const { liveNow } = await begin(news())
  // The engine answers after a minute if nothing is new.
  await vi.advanceTimersByTimeAsync(60_000)
  expect(liveNow().state).toBe("on")
  await vi.advanceTimersByTimeAsync(15_000)
  expect(liveNow().state).toBe("ended")
  replies = [news()]
  await vi.advanceTimersByTimeAsync(75_000)
  expect(liveNow().state).toBe("on")
})

test("after an update the page comes anew, but not over unsaved strokes of the brush", async () => {
  await begin(news(), news({ version: "2" }))
  expect(reload).toHaveBeenCalledOnce()

  reload.mockClear()
  vi.resetModules()
  const live = await import("./live")
  const letGo = live.keepPage()
  replies = [news(), news({ version: "2" })]
  void live.follow()
  await vi.advanceTimersByTimeAsync(0)
  expect(reload).not.toHaveBeenCalled()
  expect(live.liveNow().state).toBe("on")
  letGo()
  expect(reload).toHaveBeenCalledOnce()
})

test("a page without a key waits for the one that another tab gets", async () => {
  const { liveNow } = await begin(unknown)
  expect(liveNow().state).toBe("no_key")
  await vi.advanceTimersByTimeAsync(60_000)
  expect(asked).toHaveLength(1)
  key = "new"
  replies = [news()]
  window.dispatchEvent(new Event("storage"))
  await vi.advanceTimersByTimeAsync(0)
  expect(liveNow().state).toBe("on")
})
