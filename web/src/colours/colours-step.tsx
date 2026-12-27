import { useEffect, useState } from "react"

import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import type { Colour } from "@/engine"
import { Link, Links } from "@/parts/links"
import { useBench } from "@/project/bench"
import { Foot, InProgress, StepBody } from "@/project/foot"
import { useTexts } from "@/texts"
import { FromPhoto } from "./from-photo"
import { OwnFilaments } from "./own-filaments"
import { Brightness } from "./brightness"
import { Choice } from "./choice"
import { Palette } from "./filaments"
import { Looks, MakeColours } from "./looks"
import { chosenFor, coloursOf, isRoomFor, isSame, piecesOf, type Piece } from "./palette"
import { SpotPanel } from "./spot-panel"
import { costWords, isColoured, lackWords, listWords, type Look } from "./words"

/** Step 4: the colours of the figure, its base and its name. A click on the figure opens the part that lies there. */
export function ColoursStep() {
  const { facts, colours, piece, spots, colouring, stopColouring } = useBench()
  const t = useTexts()
  const { colours: words } = t
  const [isAsking, setAsking] = useState(false)
  const [wish, setWish] = useState<Look | null>(null)
  if (spots.spot) return <SpotPanel spot={spots.spot} />
  if (isAsking) return <OwnFilaments onDone={() => setAsking(false)} />

  const { chosen_colours, recipe } = facts
  const isService = recipe.method === "print-service"
  /** Not so for a moment after a change, until the colours are counted anew. */
  const areThere = !!colours?.full === isService
  /** The figure gets the colours of its photo or 3D model: all of them at a print service, else a few filaments. */
  const hasAll = chosen_colours.figure !== "one"
  const isOnFigure = piece === "figure" && hasAll
  /** It counts until its colours are there. */
  const wanted = colours?.to_make && piece === "figure" ? wish : null
  return (
    <>
      <PieceSwitch />
      {colouring && (
        <div className="shrink-0 border-b px-4 py-3">
          <InProgress {...colouring} onStop={stopColouring} />
        </div>
      )}
      <StepBody key={piece} className="space-y-2">
        {piece === "figure" ? <Looks wanted={wanted} onWant={setWish} /> : <Automatic />}
        {!wanted && !isOnFigure && <OneColour />}
        {isOnFigure && areThere && (isService ? <Brightness /> : <FigureFilaments />)}
        {isOnFigure && colours && <p className="text-xs text-pretty text-muted-foreground">{words.spot.hint}</p>}
        <div className="space-y-1 pt-1">
          {colours && isColoured(colours) && <p className="text-pretty">{listWords(colours, t, hasAll)}</p>}
          {lackWords({ ...facts, colours }, t).map((words) => (
            <p key={words} className="text-pretty text-muted-foreground">
              {words}
            </p>
          ))}
          {colours?.cost && <p className="text-pretty text-muted-foreground">{costWords(colours.cost, t)}</p>}
          {!wanted && !isOnFigure && !isService && colours && !isColoured(colours) && (
            <p className="text-pretty text-muted-foreground">{words.anyFilament}</p>
          )}
          {!wanted && !isService && (
            <Links>
              <Link onClick={() => setAsking(true)}>{words.own.title}</Link>
            </Links>
          )}
          {piece === "figure" && <FromPhoto />}
          {isOnFigure && !isService && <p className="text-xs text-pretty text-muted-foreground">{words.patchy}</p>}
        </div>
      </StepBody>
      <Foot>{wanted && !colouring ? <MakeColours look={wanted} /> : null}</Foot>
    </>
  )
}

/** What the base or the name gets as long as nobody chooses a colour for it. */
function Automatic() {
  const { facts, colours, piece, change } = useBench()
  const { colours: words } = useTexts()
  if (piece === "figure") return null
  const inFilaments = facts.chosen_colours.figure === "one" ? words.likeFigure : words.inSeveral[piece]
  return (
    <Choice
      isChosen={chosenFor(piece, facts) === null}
      onChoose={() => change("set_colours", { [piece]: "automatic" })}
    >
      {colours?.full ? words.inFull.automatic : inFilaments}
    </Choice>
  )
}

/** One colour for the open part. */
function OneColour() {
  const { facts, piece, change } = useBench()
  const { choose } = useTexts().colours
  const chosen = chosenFor(piece, facts)
  return (
    <Palette
      label={choose}
      chosen={chosen ? [chosen] : []}
      isRoomFor={(colour) => isRoomFor(colour, piece, facts)}
      onChange={([colour]) =>
        change(
          "set_colours",
          piece === "figure"
            ? { figure: "one", filaments: colour ? [colour] : [] }
            : { [piece]: colour ?? "automatic" },
        )
      }
    />
  )
}

/** The filaments of a figure in several of them. Each click puts one in or takes it out, and the figure follows at once. */
function FigureFilaments() {
  const { facts, colours, change } = useBench()
  const { colours: words } = useTexts()
  const known = coloursOf(colours)
  const [wanted, setWanted] = useState<Colour[] | null>(null)
  // The next click counts from the one before, even if the engine is still busy with that.
  const chosen = wanted ?? known
  const isThere = !wanted || (wanted.length === known.length && wanted.every((it) => known.some((other) => isSame(it, other))))
  useEffect(() => {
    if (isThere) setWanted(null)
  }, [isThere])
  const choose = async (next: Colour[]) => {
    // Without any, the app chooses again, and nobody knows yet what.
    setWanted(next.length > 0 ? next : null)
    if (!(await change("set_colours", { filaments: next }))) setWanted(null)
  }
  const isRoom = (colour: Colour) => isRoomFor(colour, "figure", facts, { chosen })
  return <Palette label={words.filaments} chosen={chosen} isRoomFor={isRoom} onChange={choose} isMultiple />
}

/** Which part gets the colour. A figure without a base has no other part. */
function PieceSwitch() {
  const { facts, piece, openPiece } = useBench()
  const { colours } = useTexts()
  const pieces = piecesOf(facts.recipe)
  if (pieces.length === 1) return null
  return (
    <div className="shrink-0 px-4 pt-3 pb-1 short:pt-2 short:pb-0">
      <ToggleGroup
        aria-label={colours.what}
        className="grid w-full auto-cols-fr grid-flow-col rounded-lg p-0.5 ring-1 ring-border"
        spacing={0.5}
        size="sm"
        value={[piece]}
        onValueChange={([next]) => next && openPiece(next as Piece)}
      >
        {pieces.map((id) => (
          <ToggleGroupItem key={id} value={id} className="aria-pressed:bg-accent">
            {colours.parts[id]}
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
    </div>
  )
}
