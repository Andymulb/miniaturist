import { Collapsible, CollapsibleContent } from "@/components/ui/collapsible"
import type { NoteFact, ProjectFacts } from "@/engine"
import { FoldTitle } from "@/parts/fold"
import { Link, Links } from "@/parts/links"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"
import { noteWords } from "./words"

/** What happened on the way to the figure. Nothing of it has to be done, so it is folded away. */
export function Notes({ facts }: { facts: ProjectFacts }) {
  const t = useTexts()
  return (
    <Collapsible className="px-2">
      <FoldTitle>{t.repair.goodToKnow(facts.notes.length)}</FoldTitle>
      <CollapsibleContent>
        <ul className="space-y-3 pt-2 pl-5">
          {facts.notes.map((note, i) => (
            <li key={i} className="text-xs text-pretty">
              {noteWords(note, facts, t)}
              <WhatHelps note={note} />
            </li>
          ))}
        </ul>
      </CollapsibleContent>
    </Collapsible>
  )
}

function WhatHelps({ note }: { note: NoteFact }) {
  const { show, lookAt } = useBench()
  const t = useTexts()
  const { notes } = t.repair
  switch (note.note) {
    case "loose_parts":
      return (
        <>
          {" "}
          {note.count === 1 ? t.photo.onlyOtherModel : t.photo.onlyOtherModelAll}
          <Links>
            <Link onClick={() => show("raw")}>{notes.showRaw}</Link>
          </Links>
        </>
      )
    case "made_up":
    case "raised_foot":
      return (
        <Links>
          <Link onClick={() => lookAt(note.at)}>{t.common.show}</Link>
        </Links>
      )
    default:
      return null
  }
}
