import { useEffect, useRef, useState } from "react"

interface DropAreaProps {
  /** What happens to the files if one lets go of them. */
  words: string
  onFiles: (files: File[]) => void
}

/** Takes files that are dropped anywhere on the page. Shows itself only while files hang over the page. */
export function DropArea({ words, onFiles }: DropAreaProps) {
  const [isOver, setOver] = useState(false)
  const take = useRef(onFiles)
  take.current = onFiles
  useEffect(() => {
    const stop = new AbortController()
    const on = (name: "dragenter" | "dragover" | "dragleave" | "drop", listener: (event: DragEvent) => void) =>
      window.addEventListener(name, (event) => hasFiles(event) && listener(event), { signal: stop.signal })
    const show = (event: DragEvent) => {
      // Without this, the browser would open the file instead of the page.
      event.preventDefault()
      setOver(true)
    }
    on("dragenter", show)
    on("dragover", show)
    // Every element on the way sends this event. Only outside of the window nothing comes next.
    on("dragleave", ({ relatedTarget }) => relatedTarget || setOver(false))
    on("drop", (event) => {
      event.preventDefault()
      setOver(false)
      const files = [...event.dataTransfer!.files]
      if (files.length > 0) take.current(files)
    })
    return () => stop.abort()
  }, [])
  if (!isOver) return null
  return (
    <div className="pointer-events-none fixed inset-0 z-50 grid place-items-center bg-background/95 p-6">
      <p className="grid size-full place-items-center rounded-xl border-2 border-dashed border-primary text-xl font-medium">
        {words}
      </p>
    </div>
  )
}

const hasFiles = ({ dataTransfer }: DragEvent) => dataTransfer?.types.includes("Files") ?? false

/** 3D models. */
export const MODELS = ".ply,.stl,.obj,.glb,.3mf"
/** 3D models and photos. */
const KINDS = `${MODELS},.jpg,.jpeg,.png,.webp,.tif,.tiff,.heic`
let input: HTMLInputElement

/** Opens the file dialog of the system. It offers only files of the kinds in `accept`. */
export function chooseFiles(onFiles: (files: File[]) => void, accept = KINDS) {
  // Kept, because Safari forgets an input that nobody holds.
  input = Object.assign(document.createElement("input"), { type: "file", multiple: true, accept })
  input.onchange = () => input.files?.length && onFiles([...input.files])
  input.click()
}
