import { useRef, useState } from "react"

/** What somebody has typed into a field, as long as it doesn't count yet. */
export interface Draft {
  text: string
  /** What was true when it began. */
  over: string
  /** What the person has asked for: it is on its way, or it was refused. */
  asked?: string
  /** The person has typed on after somebody else had changed the value, and so they have seen that. */
  isKnowing?: boolean
}

type Same = (typed: string, value: string) => boolean

/** What is left of a draft when something else has become true. Nothing, if that is what the person wanted. */
export function settle(draft: Draft | null, value: string, isSame: Same): Draft | null {
  if (!draft || isSame(draft.text, value)) return null
  // Meanwhile the person has gone on typing.
  if (draft.asked !== undefined && isSame(draft.asked, value)) return { ...draft, over: value, asked: undefined }
  return { ...draft, isKnowing: false }
}

interface Truth {
  value: string
  isValid: (text: string) => boolean
  isSame: Same
}

/**
 * What to do with a draft when it should count. "wait" if it is on its way or was refused, or if somebody else has changed
 * the value meanwhile: only Return, which asks `again`, or typing on puts it over theirs.
 */
export function whatToDo(draft: Draft, { value, isValid, isSame }: Truth, again: boolean): "drop" | "send" | "wait" {
  const text = draft.text.trim()
  if (!isValid(text) || isSame(text, value)) return "drop"
  return again || (draft.asked !== draft.text && (draft.isKnowing || !isOverwritten(draft, value))) ? "send" : "wait"
}

const isOverwritten = (draft: Draft, value: string) => draft.over !== value

interface DraftOptions extends Partial<Truth> {
  /** What is true now. */
  value: string
  /** Asks for what was typed. The result is null if that was refused. Without a result, the field shows what is true. */
  send: (text: string) => unknown
}

/**
 * The text of a field whose value can change at any time, because an agent works on the same figure. What the person is
 * typing always stays, and so does what was refused, so that one can correct it.
 */
export function useDraft({ value, send, isValid = isFilled, isSame = isSameText }: DraftOptions) {
  const [draft, setDraft] = useState<Draft | null>(null)
  const [known, setKnown] = useState(value)
  const onItsWay = useRef<{ text: string; done: Promise<boolean> }>(null)
  if (known !== value) {
    setKnown(value)
    setDraft(settle(draft, value, isSame))
  }
  /** Lets the text count. Returns whether it does. */
  const finish = async (again: boolean): Promise<boolean> => {
    if (!draft) return true
    if (onItsWay.current?.text === draft.text) return onItsWay.current.done
    const next = whatToDo(draft, { value, isValid, isSame }, again)
    if (next === "drop") setDraft(null)
    if (next !== "send") return next === "drop"
    const { text } = draft
    setDraft({ ...draft, asked: text })
    const done = Promise.resolve(send(text.trim())).then((result) => {
      // Meanwhile the person may have asked for something else.
      if (onItsWay.current?.done === done) {
        onItsWay.current = null
        if (result === undefined) setDraft(null)
      }
      return !!result
    })
    onItsWay.current = { text, done }
    return done
  }
  return {
    text: draft?.text ?? value,
    /** Somebody else has just changed what the person is typing. */
    isOverwritten: !!draft && isOverwritten(draft, value),
    /** The person has typed something, and it doesn't count yet. */
    isOpen: !!draft,
    type: (text: string) =>
      setDraft({ over: value, ...draft, text, isKnowing: !!draft && isOverwritten(draft, value) }),
    /** Goes back to what is true. */
    drop: () => setDraft(null),
    finish,
  }
}

const isFilled = (text: string) => text !== ""
const isSameText: Same = (typed, value) => typed.trim() === value
