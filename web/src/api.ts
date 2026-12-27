import type { Answer, Colour, Failure, Facts, Now, Operations, WhatIf } from "@/engine"

/** The engine didn't do what was asked. */
export class Failed extends Error {
  readonly why: Failure

  /** `message` is the engine's own sentence, in English. */
  constructor(why: Failure, message: string) {
    super(message)
    this.why = why
  }
}

/** Nobody answers, or this page has no key. `live` knows which and tells the person, so nobody else has to. */
export class Unreachable extends Error {}

/** The engine takes no larger files. */
const LARGEST_FILE = 1e9
/** How long one request waits for the result of work, in seconds. The next one goes on waiting. */
const PATIENCE = 45

const KEPT = "key"
const JSON_TYPE = { "Content-Type": "application/json" }
type KeyListener = (isRemote: boolean) => void
const lostKey = new Set<KeyListener>()

/** Calls `listener` whenever the engine doesn't know this page, and tells it whether that is on another computer. */
export const onLostKey = (listener: KeyListener) => void lostKey.add(listener)

/** Every tab of the browser has the same key. */
export const keyNow = () => localStorage.getItem(KEPT)

/** Exchanges a ticket from the address for the key. A used ticket doesn't matter if the page has a key already. */
export async function enter(ticket: string) {
  const reply = await fetch("/api/enter", { method: "POST", body: JSON.stringify({ ticket }), headers: JSON_TYPE })
  if (reply.ok) localStorage.setItem(KEPT, (await reply.json()).key)
}

/** On another computer, the password is the key. Returns whether it is the right one. */
export async function signIn(password: string): Promise<boolean> {
  const { ok } = await fetch("/api/hello", { headers: { Authorization: `Bearer ${password}` } })
  if (ok) {
    localStorage.setItem(KEPT, password)
    // The browser only tells the other tabs.
    window.dispatchEvent(new Event("storage"))
  }
  return ok
}

async function ask(path: string, init: RequestInit = {}): Promise<Response> {
  const headers = { ...init.headers, Authorization: `Bearer ${keyNow()}` }
  const reply = await fetch(path, { ...init, headers }).catch((error: unknown) => {
    if (init.signal?.aborted) throw error
    throw new Unreachable(String(error))
  })
  if (reply.status === 401) {
    // Only other computers hear how to get in.
    for (const listener of lostKey) listener(reply.headers.has("WWW-Authenticate"))
    throw new Unreachable("The key is missing.")
  }
  return reply
}

/** Sends JSON and gets JSON. */
async function post(path: string, body: unknown): Promise<unknown> {
  const reply = await ask(path, { method: "POST", body: JSON.stringify(body), headers: JSON_TYPE })
  if (!reply.ok) throw new Failed({ refusal: "other" }, await reply.text())
  return reply.headers.get("Content-Type")?.includes("json") ? reply.json() : undefined
}

/** What is new since `seen`. The engine answers as soon as something is, or after a minute. */
export async function askNow(seen: number, signal: AbortSignal): Promise<Now> {
  const reply = await ask(`/api/now?seen=${seen}`, { signal })
  if (!reply.ok) throw new Unreachable(`The engine answered ${reply.status}.`)
  return reply.json()
}

type Operation = keyof Operations

/**
 * Runs an operation for the person and waits until it is done. Throws `Failed` if the engine refuses. `onWork` hears of
 * work that takes longer than a moment.
 */
export async function run<O extends Operation>(
  operation: O,
  input: Operations[O],
  onWork?: (work: string) => void,
): Promise<Facts[O]> {
  const call = (operation: Operation, input: unknown, patience: number) =>
    post("/api/run", { operation, input, by: { kind: "person" }, patience }) as Promise<Answer>
  let answer = await call(operation, input, onWork ? 0.2 : PATIENCE)
  if (answer.work) onWork?.(answer.work)
  while (answer.work && !answer.failed) answer = await call("wait", { work: answer.work }, PATIENCE)
  if (answer.failed) throw new Failed((answer.data as Failure | null) ?? { refusal: "other" }, answer.text)
  return answer.data as Facts[O]
}

/** A change that the engine can try out without making the figure. */
export type Tried = {
  [O in "set_base" | "change_settings"]: { operation: O; input: Omit<Operations[O], "project"> }
}["set_base" | "change_settings"]

/** What a change would lead to. Nothing changes, and all of it is empty if the engine can't tell at the moment. */
export const whatIf = (project: string, { operation, input }: Tried) =>
  post("/api/what-if", { operation, input: { ...input, project } }) as Promise<WhatIf>

export const setFullControl = (full_control: boolean) => post("/api/settings", { full_control })

/** Lets other computers in the network in, or signs all of them out. The news tell what they need. */
export const setNetwork = (on: boolean) => post("/api/network", { on })

/** The filaments that the person has. Without any, the page offers the usual colours. */
export const setFilaments = (filaments: Colour[]) => post("/api/filaments", { filaments })

/** Shows the files of the last export in the Finder. */
export const reveal = (project: string) => post("/api/reveal", { project })

/** Answers the question of an agent. */
export const answer = (work: string, yes: boolean) => post("/api/answer", { work, yes })

/** Why a file didn't get into the engine. */
export type FileFault = "too_large" | "wrong" | "damaged" | "not_readable"

export class BadFile extends Error {
  readonly fault: FileFault

  constructor(fault: FileFault) {
    super(fault)
    this.fault = fault
  }
}

/** Hands a file to the engine and returns its path there. The next operation that names it uses it up. */
export async function upload(file: File): Promise<string> {
  if (file.size > LARGEST_FILE) throw new BadFile("too_large")
  // A folder looks like a file until somebody reads it.
  await file
    .slice(0, 1)
    .arrayBuffer()
    .catch(() => {
      throw new BadFile("not_readable")
    })
  const reply = await ask(`/api/upload?name=${encodeURIComponent(file.name)}`, { method: "POST", body: file })
  if (reply.ok) return (await reply.json()).file
  const answer: Answer | null = await reply.json().catch(() => null)
  const why = answer?.data as Failure | undefined
  if (why?.refusal === "unreadable") throw new BadFile("wrong")
  throw new Failed(why ?? { refusal: "other" }, answer?.text ?? `The engine answered ${reply.status}.`)
}

/** Something of a project as bytes: `rex/figures/7ea5/finished`. Null if it isn't there (any more). */
export async function load(path: string): Promise<Response | null> {
  const reply = await ask(`/api/projects/${path}`)
  if (reply.status === 404) return null
  if (!reply.ok) throw new Failed({ refusal: "other" }, await reply.text())
  return reply
}

/** Saves a file of the last export on this computer. Returns false if it isn't there any more. */
export async function download(project: string, kind: string, name: string): Promise<boolean> {
  const reply = await load(`${project}/export/${kind}`)
  if (!reply) return false
  const href = URL.createObjectURL(await reply.blob())
  Object.assign(document.createElement("a"), { href, download: name }).click()
  // Some browsers read it a moment later.
  setTimeout(() => URL.revokeObjectURL(href), 60_000)
  return true
}
