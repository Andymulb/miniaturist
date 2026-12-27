import type { FromPhoto as FromPhotoFact } from "@/engine"
import { useLive } from "@/live"
import { Link, Links } from "@/parts/links"
import { Sign } from "@/parts/sign"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"
import { guessWords } from "./words"

/** About colours that the figure has from its photo: how much of them is a guess, and a link to other ones. */
export function FromPhoto() {
  const { facts, colours, change, colouring } = useBench()
  const { now } = useLive()
  const { otherTry } = useTexts().colours.fromPhoto
  if (!colours?.from_photo && colours?.all_from !== "photo") return null
  // As long as the figure has another colour, nobody sees what would be other about them.
  if (facts.chosen_colours.figure === "one") return null
  return (
    <>
      {colours.from_photo && <Guess {...colours.from_photo} />}
      {!colouring && now?.ai_model.is_possible && (
        <Links>
          <Link onClick={() => change("set_colours", { figure: "photo", other_try: true })}>{otherTry}</Link>
        </Links>
      )}
    </>
  )
}

/** How much of the colours is a guess. */
export function Guess(fact: FromPhotoFact) {
  const t = useTexts()
  return (
    <span className="flex gap-1.5 text-xs text-pretty text-muted-foreground">
      <Sign tone="guess" className="mt-0 size-3.5" />
      <span>{guessWords(fact, t)}</span>
    </span>
  )
}
