import { Terms } from "@/drafts/terms"
import type { AiModel } from "@/engine"
import { useLive } from "@/live"
import { modelInUse } from "@/next"
import { useBench } from "@/project/bench"
import { NextButton } from "@/project/next-button"
import { useTexts } from "@/texts"
import { Choice } from "./choice"
import { lookOf, takesWords, type Look } from "./words"

const toLoad = (model?: AiModel) => (model?.to_load_bytes ?? 0) + (model?.colours_to_load_bytes ?? 0)

/**
 * The three looks of a figure. `wanted` is one that needs colours from the photo which nobody has made yet: then this says
 * what has to be loaded and how long it takes, and `MakeColours` is the button for it.
 */
export function Looks({ wanted, onWant }: { wanted: Look | null; onWant: (look: Look | null) => void }) {
  const { facts, colours, colouring, change } = useBench()
  const { now } = useLive()
  const t = useTexts()
  const { colours: words } = t
  const [model, from] = [now?.ai_model, colours?.all_from]
  const toMake = !!colours?.to_make
  const present = lookOf(facts)
  const isPossible = !!from && (!toMake || model?.is_possible !== false)
  const isPlain = present === "one" && facts.chosen_colours.filaments === null
  const shown = wanted ?? (present === "one" && !isPlain ? null : present)

  const choose = (look: Look) => {
    if (look !== "one" && toMake) return onWant(look)
    onWant(null)
    if (look === "one") {
      if (!isPlain) void change("set_colours", { figure: "one", filaments: [], full: false })
    } else if (look !== present) {
      void change("set_colours", { ...(present === "one" && { figure: from! }), full: look === "full" })
    }
  }
  const why = () => {
    if (isPossible || !colours || !modelInUse(facts)) return null
    if (toMake) return t.failures.not_this_computer
    return facts.photos.length > 0 ? words.fromPhoto.onlyHere : words.noColours
  }
  return (
    <>
      <div role="group" aria-label={words.look} className="grid auto-cols-fr grid-flow-col gap-2">
        {(["one", "few", "full"] as const).map((look) => (
          <Choice
            key={look}
            isChosen={shown === look}
            // What is being made is for the look that was chosen when it began.
            isDisabled={(!!colouring && toMake) || (look !== "one" && !isPossible)}
            onChoose={() => choose(look)}
          >
            {words.looks[look]}
          </Choice>
        ))}
      </div>
      {why() && <p className="text-xs text-pretty text-muted-foreground">{why()}</p>}
      {shown === "full" && <p className="text-xs text-pretty text-muted-foreground">{words.service}</p>}
      {wanted && !colouring && model && (
        <div className="space-y-1.5 pt-1">
          {model.to_load_bytes > 0 && <Terms bytes={toLoad(model)} />}
          <p className="text-xs text-pretty text-muted-foreground">
            {/* The terms have named the size already. */}
            {takesWords(model.to_load_bytes > 0 ? { ...model, colours_to_load_bytes: 0 } : model, t, false)}
          </p>
        </div>
      )}
    </>
  )
}

/** The filled button while the figure lacks the colours for the look that somebody has chosen. */
export function MakeColours({ look }: { look: Look }) {
  const { change } = useBench()
  const { now } = useLive()
  const t = useTexts()
  const bytes = toLoad(now?.ai_model)
  const make = () => change("set_colours", { figure: "photo", full: look === "full" })
  return <NextButton first={{ button: t.colours.fromPhoto.make(bytes > 0 ? t.gigabytes(bytes) : null), onClick: make }} />
}
