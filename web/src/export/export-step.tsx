import { useId, useState, type ReactNode } from "react"

import { Guess } from "@/colours/from-photo"
import { isColoured, isColourful, listWords } from "@/colours/words"
import { Button } from "@/components/ui/button"
import { Field, FieldLabel } from "@/components/ui/field"
import { Switch } from "@/components/ui/switch"
import { printAnswer } from "@/answers"
import type { OnPurpose } from "@/engine"
import { useLive } from "@/live"
import { Sign } from "@/parts/sign"
import { useBench } from "@/project/bench"
import { Foot, StepBody } from "@/project/foot"
import { useTexts, type Texts } from "@/texts"
import { FileRow } from "./file-row"
import { AfterExport, LastExport, useLastFiles } from "./last-export"
import { kindsFor, openSlicer, opensSlicer } from "./out"

/** Step 5: what gets printed, the files, and what became of them. */
export function ExportStep() {
  const { facts } = useBench()
  const { exporting } = useTexts()
  const { isRemote } = useLive()
  const files = useLastFiles()
  const last = facts.exports.at(-1)
  const isCurrent = !!last && facts.changed_since_export === false
  const isService = facts.recipe.method === "print-service"
  const words = facts.colours && isColourful(facts.colours) ? exporting.colouredKinds : exporting.kinds
  return (
    <>
      <StepBody className="space-y-5">
        {last && <LastExport {...last} files={files} />}
        {!isCurrent && facts.print_check?.passed === false && <WillFail />}
        <Figure />
        {!isCurrent && (
          <section className="space-y-3">
            <h3 className="font-medium">{exporting.files}</h3>
            <ul className="space-y-1.5">
              {kindsFor(facts).map((kind) => (
                <FileRow key={kind} kind={kind}>
                  {kind.toUpperCase()}
                  <span className="ml-auto text-xs text-muted-foreground">
                    {isService && kind === "3mf" ? exporting.forService : words[kind]}
                  </span>
                </FileRow>
              ))}
            </ul>
            {!isService && !isRemote && <OpenAfter />}
          </section>
        )}
      </StepBody>
      <Foot>{isCurrent ? <AfterExport {...last} files={files} /> : undefined}</Foot>
    </>
  )
}

function WillFail() {
  const { facts, goTo, show } = useBench()
  const { exporting } = useTexts()
  const { problems, warnings } = facts.print_check!
  const look = () => {
    goTo("repair")
    show("figure")
  }
  return (
    <div className="space-y-2 rounded-lg border border-destructive/30 bg-destructive-soft px-3 py-2.5">
      <p className="flex gap-2">
        <Sign tone="problem" />
        <span>
          <span className="font-medium">{exporting.willFail}</span> {exporting.marked}
        </span>
      </p>
      <Button variant="outline" className="ml-6" onClick={look}>
        {exporting.look(problems.length - warnings)}
      </Button>
    </div>
  )
}

/** The figure in numbers, all of them measured. */
function Figure() {
  const { facts, colouring } = useBench()
  const t = useTexts()
  const { print_check, recipe, on_purpose, colours } = facts
  if (!print_check) return null
  const { passed, problems, warnings, size_with_base_mm } = print_check
  const size = size_with_base_mm.map(t.number).join(" × ")
  const found = [
    ...(passed ? [] : [t.start.problems(problems.length - warnings)]),
    ...(warnings > 0 ? [t.repair.warnings(warnings)] : []),
  ]
  const changes = on_purpose ? changesOf(on_purpose, t) : []
  return (
    <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-2">
      <Row title={recipe.base.shape === "none" ? t.exporting.sizeAlone : t.exporting.size}>{size}&nbsp;mm</Row>
      <Row title={t.files.method}>{t.files.methods[recipe.method]}</Row>
      {colours && (isColoured(colours) || colouring) && (
        <Row title={t.colours.row}>
          {listWords(colours, t)}
          {colouring && <span className="block text-pretty text-muted-foreground">{t.colours.notYet}</span>}
          {colours.from_photo && <Guess {...colours.from_photo} />}
          {isColourful(colours) && recipe.method !== "print-service" && (
            <span className="block text-xs text-pretty text-muted-foreground">{t.colours.slicerAsks}</span>
          )}
        </Row>
      )}
      <Row title={t.exporting.check}>
        <span className="flex gap-1.5">
          <Sign tone={printAnswer(facts, false, t).tone} />
          {passed ? t.repair.passed : t.exporting.notPassed}
        </span>
        {found.length > 0 && <span className="block pl-5.5 text-balance">{found.join(", ")}</span>}
      </Row>
      {changes.length > 0 && (
        <>
          <dt className="col-span-2 mt-1 text-muted-foreground">{t.exporting.changed}</dt>
          {changes.map((change) => (
            <dd key={change} className="col-span-2 -mt-1.5 text-pretty">
              {change}
            </dd>
          ))}
        </>
      )}
    </dl>
  )
}

function Row({ title, children }: { title: string; children: ReactNode }) {
  return (
    <>
      <dt className="text-muted-foreground">{title}</dt>
      <dd>{children}</dd>
    </>
  )
}

/** What the figure shows other than the raw model, one line for each kind. */
function changesOf(made: OnPurpose, { exporting, mm }: Texts): string[] {
  const lines = [
    made.thickened > 0 && exporting.thickened(made.thickened, mm(made.thickened_up_to_mm)),
    made.taken_off > 0 && exporting.takenOff(made.taken_off),
    made.smoothed > 0 && exporting.smoothed(made.smoothed),
    made.holes_closed > 0 && exporting.holes(made.holes_closed),
    made.cut_flat > 0 && exporting.cutFlat,
    made.feet_up_to_mm > 0 && exporting.feet(mm(made.feet_up_to_mm)),
    made.legs_up_to_mm > 0 && exporting.legs(mm(made.legs_up_to_mm)),
  ]
  return lines.filter((line) => line !== false)
}

function OpenAfter() {
  const { facts } = useBench()
  const { exporting } = useTexts()
  const id = useId()
  const [isOn, setOn] = useState(() => opensSlicer(facts.recipe.method))
  const turn = (isOn: boolean) => {
    openSlicer(isOn)
    setOn(isOn)
  }
  return (
    <Field orientation="horizontal">
      <FieldLabel htmlFor={id} className="font-normal">
        {exporting.openAfter}
      </FieldLabel>
      <Switch id={id} checked={isOn} onCheckedChange={turn} />
    </Field>
  )
}
