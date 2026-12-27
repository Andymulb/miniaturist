import { DownloadIcon, FolderIcon } from "lucide-react"
import { useState } from "react"

import { download, reveal, Unreachable } from "@/api"
import { Button } from "@/components/ui/button"
import type { Export } from "@/engine"
import { bringToStart } from "@/intake"
import { useLive } from "@/live"
import { chooseFiles } from "@/parts/drop-area"
import { Sign } from "@/parts/sign"
import { useBench } from "@/project/bench"
import { Ways } from "@/project/next-button"
import { useTexts } from "@/texts"
import { FileRow } from "./file-row"
import { exportOf, filesOf } from "./out"

/** What one can do with the files of the last export. Whether they are still there only turns out then. */
export function useLastFiles() {
  const { facts } = useBench()
  const { project, exports } = facts
  const time = exports.at(-1)?.time
  /** When the files were written that are gone. */
  const [gone, setGone] = useState<string>()
  const note = (isThere: boolean) => setGone(isThere ? undefined : time)
  return {
    isGone: !!gone && gone === time,
    /** Shows them in their folder. */
    show: () =>
      reveal(project).then(
        () => note(true),
        // If the connection broke, the page says so.
        (error: unknown) => note(error instanceof Unreachable),
      ),
    /** Saves one of them on this computer. */
    save: (kind: string, name: string) => download(project, kind, name).then(note, () => note(true)),
  }
}

type LastFiles = ReturnType<typeof useLastFiles>

/** The slicer in which this window has just opened the files of an export. */
function useSlicer(file: string): string | null {
  const { exported } = useBench()
  return exported?.files[0] === file ? exported.opened_in : null
}

/** The files that were written last, whether they still show the figure as it is, and what to do with them. */
export function LastExport({ file, time, by, files }: Export & { files: LastFiles }) {
  const { facts } = useBench()
  const t = useTexts()
  const { exporting } = t
  const { isRemote } = useLive()
  const slicer = useSlicer(file)
  const { changed_since_export: hasChanged, recipe } = facts
  const all = filesOf(file)
  const when = t.when(time)
  const howOn = recipe.method === "print-service" ? exporting.upload : exporting.open
  // The filled button shows them already, or says that they are gone.
  const isShown = hasChanged === false && !slicer
  return (
    <section className="space-y-3 rounded-lg border p-3">
      <h3 className="flex gap-2 font-medium">
        <Sign tone={hasChanged ? "warning" : "passed"} />
        {exporting.done(by.kind === "agent" ? exporting.exportedBy(when, by.name) : when)}
      </h3>
      {hasChanged && <p className="text-pretty">{exporting.isOlder}</p>}
      {(!hasChanged || isRemote) && (
        <ul className="space-y-1.5">
          {all.map(({ kind, name }) => (
            <FileRow key={kind} kind={kind}>
              <span className="min-w-0 wrap-anywhere">{name}</span>
              {isRemote && (
                <Button
                  variant="outline"
                  size="icon-sm"
                  className="ml-auto"
                  aria-label={exporting.download(name)}
                  onClick={() => files.save(kind, name)}
                >
                  <DownloadIcon />
                </Button>
              )}
            </FileRow>
          ))}
        </ul>
      )}
      {!hasChanged && !files.isGone && (
        <p className="text-pretty wrap-anywhere">{slicer ? exporting.openIn(slicer) : howOn(all[0].name)}</p>
      )}
      {!isRemote && !isShown && <InFinder onClick={files.show} />}
      {files.isGone && hasChanged !== false && <FilesGone />}
    </section>
  )
}

/** The buttons as long as the last export shows the figure as it is: to its files, and to the next figure. */
export function AfterExport({ file, files }: Export & { files: LastFiles }) {
  const bench = useBench()
  const t = useTexts()
  const { isRemote } = useLive()
  const slicer = useSlicer(file)
  const { exporting } = t
  const next = { button: t.start.newFigure, onClick: () => chooseFiles(bringToStart) }
  if (files.isGone) {
    const again = () => bench.change("export", exportOf(bench, t))
    return <Ways button={exporting.again} why={exporting.cantShow} onClick={again} other={next} />
  }
  if (slicer) return <Ways {...next} />
  if (!isRemote) return <Ways button={exporting.showFiles} onClick={files.show} other={next} />
  const [{ kind, name }] = filesOf(file)
  return <Ways button={exporting.download(name)} onClick={() => files.save(kind, name)} other={next} />
}

export function InFinder({ size, onClick }: { size?: "sm"; onClick: () => void }) {
  const { exporting } = useTexts()
  return (
    <Button variant="outline" size={size} onClick={onClick}>
      <FolderIcon /> {exporting.finder}
    </Button>
  )
}

export function FilesGone() {
  const { exporting } = useTexts()
  return (
    <span role="status" className="order-last basis-full text-xs text-destructive">
      {exporting.cantShow}
    </span>
  )
}
