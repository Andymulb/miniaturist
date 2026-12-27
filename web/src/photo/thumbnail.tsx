import { usePicture } from "@/pictures"
import { useBench } from "@/project/bench"

/** A photo of the project, small, beside its name. */
export function Thumbnail({ photo }: { photo: string }) {
  const picture = usePicture(`${useBench().facts.project}/photos/${photo}`)
  return (
    <span className="size-11 shrink-0 overflow-hidden rounded-md bg-muted">
      {picture && <img src={picture} alt="" className="size-full object-cover" />}
    </span>
  )
}
