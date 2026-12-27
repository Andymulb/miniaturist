import { useEffect, useState } from "react"

import { load } from "@/api"

/**
 * A picture of a project for an `<img>`. The browser can't fetch it by itself, because it doesn't know the key. Undefined
 * while it loads or if there is none. Another `version` loads it again.
 */
export function usePicture(path: string | null, version?: unknown): string | undefined {
  const [url, setUrl] = useState<string>()
  useEffect(() => {
    if (!path) return setUrl(undefined)
    let isOver = false
    let made: string | undefined
    void load(path)
      .then((reply) => reply?.blob())
      .then((blob) => {
        if (isOver) return
        made = blob && URL.createObjectURL(blob)
        setUrl(made)
      })
      // Without its picture, everything else still works.
      .catch(() => isOver || setUrl(undefined))
    return () => {
      isOver = true
      if (made) URL.revokeObjectURL(made)
    }
  }, [path, version])
  return url
}
