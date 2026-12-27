import { BoxIcon, PenLineIcon, PlusIcon, XIcon } from "lucide-react"
import { useId } from "react"

import { Button } from "@/components/ui/button"
import { Field, FieldLabel } from "@/components/ui/field"
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group"
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { Spinner } from "@/components/ui/spinner"
import type { Method, Model, PhotoInUse } from "@/engine"
import { useLive } from "@/live"
import { modelInUse } from "@/next"
import { NumberField } from "@/parts/number-field"
import { TextField } from "@/parts/text-field"
import { Thumbnail } from "@/photo/thumbnail"
import { useBench } from "@/project/bench"
import { Foot, StepBody } from "@/project/foot"
import { useTexts } from "@/texts"
import { TurnUp } from "./turn-up"

/** Step 1: what the figure is called and made from, how large it gets, how it is printed and which side is up. */
export function FilesStep() {
  const { facts, change, isTurningUp, turnUp } = useBench()
  const { files } = useTexts()
  if (isTurningUp) return <TurnUp />
  const { height_mm, method } = facts.recipe
  return (
    <>
      <StepBody className="space-y-5">
        <TextField
          label={files.name}
          value={facts.name}
          maxLength={60}
          onChange={(name) => change("change_settings", { name })}
        />
        <div className="grid gap-x-3 gap-y-5 xl:grid-cols-[7rem_minmax(0,1fr)]">
          <NumberField
            label={files.height}
            unit="mm"
            value={height_mm}
            hint={files.heightHint}
            onChange={(height_mm) => change("change_settings", { height_mm })}
          />
          <PrintMethod value={method} onChange={(method) => change("change_settings", { method })} />
        </div>
        <Models />
        <Photos />
        {/* How the figure stands on its feet belongs to step 3. */}
        <Button variant="outline" onClick={() => turnUp(true)}>
          {files.whichSide}
        </Button>
      </StepBody>
      <Foot />
    </>
  )
}

function PrintMethod({ value, onChange }: { value: Method; onChange: (method: Method) => void }) {
  const { files } = useTexts()
  const id = useId()
  return (
    <Field>
      <FieldLabel htmlFor={id}>{files.method}</FieldLabel>
      <Select items={files.methods} value={value} onValueChange={(method) => method && onChange(method)}>
        <SelectTrigger id={id} className="w-full">
          <SelectValue className="truncate" />
        </SelectTrigger>
        <SelectContent alignItemWithTrigger={false} align="end" className="w-auto">
          {Object.entries(files.methods).map(([method, name]) => (
            <SelectItem key={method} value={method}>
              {name}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </Field>
  )
}

/** The 3D models. Only one of them becomes the figure. */
function Models() {
  const { facts, change, drafts, goToDrafts } = useBench()
  const { files, drafts: words } = useTexts()
  const { now } = useLive()
  const { models } = facts
  const nameOf = ({ draft, original }: Model) => (draft ? words.madeFrom(draft, original) : original)
  return (
    <section>
      <h3 className="mb-1.5 font-medium">{files.models}</h3>
      {models.length === 1 ? (
        <p className="flex items-center gap-2.5">
          <BoxIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
          <span className="truncate">{nameOf(models[0])}</span>
        </p>
      ) : (
        <>
          <RadioGroup
            aria-label={files.models}
            value={modelInUse(facts)?.id}
            onValueChange={(model) => change("change_settings", { model: model as string })}
          >
            {models.map((model) => (
              <label key={model.id} className="flex items-center gap-2.5">
                <RadioGroupItem value={model.id} />
                <span className="truncate">{nameOf(model)}</span>
              </label>
            ))}
          </RadioGroup>
          <p className="mt-1.5 text-xs text-muted-foreground">{files.modelsHint}</p>
        </>
      )}
      {facts.photos.length > 0 && now?.ai_model.is_possible && (
        <Button variant="outline" className="mt-3" onClick={goToDrafts}>
          {drafts.drafting && <Spinner className="text-primary" />}
          {facts.drafts.length > 0 || drafts.drafting ? words.chooseOther : words.fromPhoto}
        </Button>
      )}
    </section>
  )
}

function Photos() {
  const { facts, chooseFiles } = useBench()
  const { files } = useTexts()
  const { photos } = facts
  const hint = photos.length === 0 ? files.noPhoto : photos.length === 1 ? files.onePhoto : null
  return (
    <section>
      <h3 className="mb-1.5 font-medium">{files.photos}</h3>
      <ul className="space-y-2">
        {photos.map((photo) => (
          <Photo key={photo.id} {...photo} />
        ))}
      </ul>
      {hint && <p className="mt-1.5 text-xs text-pretty text-muted-foreground">{hint}</p>}
      <Button variant="outline" className="mt-3" onClick={chooseFiles}>
        <PlusIcon /> {files.add}
      </Button>
    </section>
  )
}

function Photo({ id, original, subjects, cut_out }: PhotoInUse) {
  const { change, paint } = useBench()
  const { files } = useTexts()
  const found = subjects.length
  // Most photos show one subject, and nothing follows from that.
  const more =
    "file" in cut_out ? files.ownCutOut : found === 0 ? files.noSubject : found > 1 ? files.subjects(found) : null
  return (
    <li className="flex items-center gap-2.5">
      <Thumbnail photo={id} />
      <span className="min-w-0 flex-1">
        <span className="block truncate">{original}</span>
        {more && <span className="block text-xs text-muted-foreground">{more}</span>}
      </span>
      <Button
        variant="ghost"
        size="icon"
        title={files.correct}
        aria-label={files.correctOf(original)}
        onClick={() => paint(id)}
      >
        <PenLineIcon />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        title={files.takeOut(original)}
        aria-label={files.takeOut(original)}
        onClick={() => change("cut_out", { photo: id, subjects: [0] })}
      >
        <XIcon />
      </Button>
    </li>
  )
}
