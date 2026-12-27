import { useLive } from "@/live"
import { useTexts } from "@/texts"

/**
 * What has to be loaded before the first 3D model from a photo, and the licence that a person accepts with it. The part for
 * the colours alone needs none.
 */
export function Terms({ bytes, hasLicence = true }: { bytes: number; hasLicence?: boolean }) {
  const { drafts, gigabytes } = useTexts()
  const { now } = useLive()
  const [before, link, after] = drafts.licence
  if (!hasLicence) return <p className="text-pretty text-muted-foreground">{drafts.loadsColours(gigabytes(bytes))}</p>
  return (
    <p className="text-pretty text-muted-foreground">
      {drafts.loads(gigabytes(bytes))} {before}
      <a
        className="rounded-sm text-foreground underline underline-offset-3 outline-none focus-visible:ring-3 focus-visible:ring-ring"
        href={now?.ai_model.licence}
        target="_blank"
        rel="noreferrer"
      >
        {link}
      </a>
      {after}
    </p>
  )
}
