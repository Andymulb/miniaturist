import { Spinner } from "@/components/ui/spinner"
import type { Doing } from "@/engine"
import { isBad, type FileLine } from "@/intake"
import { Sign } from "@/parts/sign"
import { BadFiles } from "@/parts/trouble"
import { useTexts } from "@/texts"

/** The files of a drop on their way to a new figure, one line for each. */
export function FileList({ files, doing }: { files: FileLine[]; doing: Doing | "sending" }) {
  const { common } = useTexts()
  return (
    <section className="mx-auto max-w-lg space-y-4 rounded-xl border p-6">
      <h1 className="flex items-center gap-3 text-xl font-medium" aria-live="polite">
        <Spinner className="size-5 shrink-0 text-primary" />
        {common.work[doing]}
      </h1>
      <ul className="space-y-2">
        {files.map((file, i) => (
          <li key={i} className="flex gap-2.5">
            {file.state === "waiting" ? (
              <Spinner className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
            ) : (
              <Sign tone={isBad(file) ? "problem" : "passed"} />
            )}
            {isBad(file) ? <BadFiles files={[file]} /> : <span className="min-w-0 truncate">{file.name}</span>}
          </li>
        ))}
      </ul>
    </section>
  )
}
