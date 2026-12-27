import { useEffect, useEffectEvent, useState } from "react"

import { load, upload } from "@/api"
import type { PhotoInUse } from "@/engine"
import { keepPage } from "@/live"
import type { Bench } from "@/project/bench"
import { Easel, type EaselPictures, type EaselState } from "./easel"

/** A cut-out that somebody corrects. */
export interface Painting {
  photo: PhotoInUse
  /** Null while the photo loads. */
  easel: Easel | null
  state: EaselState | null
  /** Makes it the photo's cut-out. */
  save: () => void
  /** Goes back, without the strokes. */
  leave: () => void
}

/** The cut-out that the bench wants to have painted, or null. */
export function usePainting({ facts, painting, paint, change, stage, fail, forgive }: Bench): Painting | null {
  const photo = facts.photos.find(({ id }) => id === painting)
  const [easel, setEasel] = useState<Easel | null>(null)
  const [state, setState] = useState<EaselState | null>(null)
  const id = photo?.id

  const open = useEffectEvent(async () => {
    const easel = await Easel.open(photo!.cut_out, await picturesOf(facts.project, photo!))
    const at = stage?.windowOf(photo!.id)
    if (at) easel.lie(at, photo!.size_px[0])
    return easel
  })
  useEffect(() => {
    if (!id) return
    let isOver = false
    let mine: Easel | undefined
    open()
      .then((easel) => {
        if (isOver) return easel.dispose()
        mine = easel
        easel.onChange = setState
        setState(easel.state)
        setEasel(easel)
      })
      .catch((error: unknown) => {
        if (isOver) return
        fail(error)
        paint(null)
      })
    return () => {
      isOver = true
      mine?.dispose()
      setEasel(null)
      setState(null)
    }
  }, [id])

  const isChanged = !!state?.isChanged
  useEffect(() => (isChanged ? keepPage() : undefined), [isChanged])
  // Somebody else has taken the photo out of the project.
  const isGone = !!painting && !photo
  useEffect(() => {
    if (isGone) paint(null)
  }, [isGone])

  if (!photo) return null
  const leave = () => {
    forgive()
    // The photo view shows the same place again.
    if (easel) stage?.layPhoto(photo.id, easel.windowFor(photo.size_px[0]))
    paint(null)
  }
  const save = async () => {
    if (!easel) return
    const input = easel.result().then(async (result) => {
      return { photo: photo.id, ...("picture" in result ? { file: await upload(result.picture) } : result) }
    })
    if (!(await change("cut_out", input))) return
    leave()
  }
  return { photo, easel, state, save, leave }
}

async function picturesOf(project: string, { id, subjects }: PhotoInUse): Promise<EaselPictures> {
  const get = async (what: string) => {
    const reply = await load(`${project}/photos/${id}${what}`)
    if (!reply) throw new Error(`There is no picture of ${id}.`)
    return reply.blob()
  }
  const [photo, cutOut, ...shapes] = await Promise.all([
    get(""),
    get("/cut-out"),
    // One subject alone is what the cut-out shows already.
    ...(subjects.length > 1 ? subjects : []).map(async ({ number }) => {
      return [number, await get(`/cut-out?subject=${number}`)] as const
    }),
  ])
  return { photo, cutOut, subjects: new Map(shapes) }
}
