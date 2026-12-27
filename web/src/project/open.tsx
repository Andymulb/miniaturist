import { DRAFTS, type Address } from "@/address"
import { Question } from "@/agents/question"
import { ModelPanel } from "@/drafts/panel"
import { DraftsRoom, useTiles } from "@/drafts/room"
import type { ProjectFacts } from "@/engine"
import { Frame } from "@/frame"
import type { FileLine } from "@/intake"
import { modelInUse } from "@/next"
import { DropArea } from "@/parts/drop-area"
import { CutOutPanel, CutOutRoom } from "@/photo/cut-out"
import { usePainting } from "@/photo/painting"
import { useTexts } from "@/texts"
import { Answers } from "./answers"
import { Bar } from "./bar"
import { BenchContext, useNewBench } from "./bench"
import { useKeptFocus } from "./foot"
import { Room } from "./room"
import { Steps } from "./steps"

interface OpenProjectProps {
  facts: ProjectFacts
  /** False while newer facts are on their way. */
  isUpToDate: boolean
  step: Address["step"]
  badFiles: FileLine[]
}

/** The bench with a project on it. */
export function OpenProject({ facts, isUpToDate, badFiles, ...props }: OpenProjectProps) {
  const { start } = useTexts()
  // Whoever opens a project wants to know how the figure is.
  const step = props.step && props.step !== DRAFTS ? props.step : "repair"
  // Without a 3D model there is no figure, so everything else waits until it is there.
  const isAtModel = !modelInUse(facts) || props.step === DRAFTS
  const bench = useNewBench({ facts, isUpToDate, step, isAtModel, badFiles })
  const painting = usePainting(bench)
  const pages = useTiles(bench)
  const hasTiles = isAtModel && pages.length > 0
  return (
    <BenchContext value={bench}>
      <Frame
        bar={<Bar />}
        steps={
          <div {...useKeptFocus()} className="flex min-h-0 flex-1 flex-col outline-none">
            {painting ? <CutOutPanel {...painting} /> : isAtModel ? <ModelPanel /> : <Steps />}
          </div>
        }
        question={<Question />}
        answers={!isAtModel && <Answers />}
        isPainting={!!painting}
        isLarge={!!painting || hasTiles || bench.view === "photo"}
      >
        <div className="contents" inert={!!painting || hasTiles}>
          <Room />
        </div>
        {hasTiles && !painting && <DraftsRoom pages={pages} />}
        {painting && <CutOutRoom {...painting} />}
      </Frame>
      <DropArea words={start.dropAdd(facts.name)} onFiles={bench.addFiles} />
    </BenchContext>
  )
}
