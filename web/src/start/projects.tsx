import { cn } from "cn"
import { BoxIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { useState } from "react"

import { addressOf } from "@/address"
import { run } from "@/api"
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { doingWords } from "@/drafts/drafts"
import type { ProjectLine } from "@/engine"
import { useLive } from "@/live"
import { Sign, type Tone } from "@/parts/sign"
import { usePicture } from "@/pictures"
import { useTexts, type Texts } from "@/texts"

interface ProjectsProps {
  projects: ProjectLine[]
  onNew: () => void
  /** Tells the person that something didn't work. */
  onFail: (error: unknown) => void
}

/** The list of all figures. */
export function Projects({ projects, onNew, onFail }: ProjectsProps) {
  const { start } = useTexts()
  return (
    <>
      <div className="flex items-end justify-between gap-4">
        <div>
          <h1 className="text-3xl font-medium">{start.list}</h1>
          <p className="mt-1 text-muted-foreground">{start.dropHint}</p>
        </div>
        <Button size="lg" className="px-4" onClick={onNew}>
          <PlusIcon /> {start.newFigure}
        </Button>
      </div>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-5">
        {projects.map((project) => (
          <Project key={project.project} project={project} onFail={onFail} />
        ))}
      </ul>
    </>
  )
}

function Project({ project, onFail }: { project: ProjectLine; onFail: (error: unknown) => void }) {
  const t = useTexts()
  const { now } = useLive()
  const id = project.project
  const isDamaged = "problem" in project
  const name = isDamaged ? id : project.name
  // Without a 3D model it is the first photo, if there is one.
  const isPhoto = !isDamaged && !project.has_model
  // Until a new figure is made, for example after an update, it is the last one.
  const picture = usePicture(`${id}/picture`, !isDamaged && `${project.changed} ${project.passed}`)
  const work = now?.works.find((work) => work.project === id && work.doing)
  return (
    <li className="group relative flex flex-col overflow-hidden rounded-xl border bg-card focus-within:border-ring hover:border-input has-[a:focus-visible]:ring-3 has-[a:focus-visible]:ring-ring">
      <div
        className={cn(
          "relative grid aspect-square place-items-center",
          picture && !isPhoto ? "bg-picture" : "bg-stage",
        )}
      >
        {picture ? (
          // The engine draws a figure on light grey. So the ground of the page shines through.
          <img
            src={picture}
            alt=""
            className={cn("absolute inset-0 size-full", isPhoto ? "object-cover object-top" : "mix-blend-multiply")}
          />
        ) : (
          <BoxIcon aria-hidden className="size-8 text-muted-foreground/50" />
        )}
      </div>
      <div className="flex flex-1 flex-col gap-1 p-3 pt-2.5">
        <h2 className="truncate pr-8 text-md font-medium">
          {/* The link covers the whole card. */}
          <a href={addressOf(id)} className="outline-none after:absolute after:inset-0">
            {name}
          </a>
        </h2>
        {work ? (
          <p className="flex items-center gap-2 text-xs">
            <Spinner className="size-4 shrink-0 text-primary" />
            {work.by.kind === "agent"
              ? t.agents.doing(work.by.name, doingWords(work.doing!, work.progress, t))
              : doingWords(work.doing!, work.progress, t)}
          </p>
        ) : (
          (isDamaged ? [{ tone: "problem" as const, words: t.start.damaged }] : statesOf(project, t)).map(
            ({ tone, words }) => (
              <p key={words} className="flex gap-2 text-xs">
                <Sign tone={tone} className="mt-px" />
                <span className="min-w-0 text-pretty">{words}</span>
              </p>
            ),
          )
        )}
        {!isDamaged && <p className="mt-auto pt-1 text-xs text-muted-foreground">{t.when(project.changed)}</p>}
      </div>
      <Delete id={id} name={name} onFail={onFail} />
    </li>
  )
}

/** Both answers of a figure in a few words. */
function statesOf(project: Extract<ProjectLine, { name: string }>, t: Texts): { tone: Tone; words: string }[] {
  const { has_model, drafts, passed, problems, warnings, photo_answer: photo } = project
  if (!has_model) return [{ tone: "unknown", words: drafts > 0 ? t.drafts.waiting(drafts) : t.start.noModel }]
  if (passed === null) return [{ tone: "unknown", words: t.repair.notChecked }]
  const print: { tone: Tone; words: string } = !passed
    ? { tone: "problem", words: t.start.problems(problems) }
    : warnings > 0
      ? { tone: "warning", words: t.start.passedWith(warnings) }
      : { tone: "passed", words: t.start.passed }
  switch (photo.answer) {
    case "matches": {
      const gap = photo.may_differ
      if (photo.unclear > 0 && !gap) return [print, { tone: "guess", words: t.photo.someUnclearShort(photo.unclear) }]
      if (!gap) return [print, { tone: "passed", words: t.photo.withinShort(t.mm(photo.within_mm)) }]
      const mayDiffer = gap.kind === "missing" ? t.photo.maybeMissing : t.photo.maybeTooMuch
      return [print, { tone: "guess", words: mayDiffer(t.mm(gap.size_mm)) }]
    }
    case "differs": {
      const differs = photo.kind === "missing" ? t.photo.missing : t.photo.extra
      return [print, { tone: "problem", words: differs(t.mm(photo.size_mm)) }]
    }
    case "unclear":
    case "other_side_up":
      return [print, { tone: "guess", words: t.photo.unclearShort }]
    case "no_photo":
      return [print, { tone: "unknown", words: t.photo.noPhoto }]
    case "no_subject":
      return [print, { tone: "unknown", words: t.photo.noSubject }]
    case "failed":
      return [print, { tone: "unknown", words: t.photo.failed }]
    case "not_compared":
      return [print, { tone: "unknown", words: t.photo.notComparedShort }]
  }
}

interface DeleteProps {
  id: string
  name: string
  onFail: (error: unknown) => void
}

/** The button that deletes a figure, and the question before it does. */
function Delete({ id, name, onFail }: DeleteProps) {
  const { start } = useTexts()
  const [isAsking, setAsking] = useState(false)
  const remove = () => {
    setAsking(false)
    // The news take it off the list.
    void run("delete_project", { project: id }).catch(onFail)
  }
  return (
    <AlertDialog open={isAsking} onOpenChange={setAsking}>
      <AlertDialogTrigger
        render={
          <Button
            variant="ghost"
            size="icon-sm"
            className="absolute right-2 bottom-2 text-muted-foreground"
            aria-label={start.delete(name)}
          />
        }
      >
        <Trash2Icon />
      </AlertDialogTrigger>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{start.deleteTitle(name)}</AlertDialogTitle>
          <AlertDialogDescription>{start.deleteWhat}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>{start.deleteNo}</AlertDialogCancel>
          <AlertDialogAction variant="destructive" onClick={remove}>
            {start.deleteYes}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
