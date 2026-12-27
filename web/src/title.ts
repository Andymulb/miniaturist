import { useEffect } from "react"

import { useQuestions } from "@/agents/asked"

/** The title of the tab: the project, and before it the number of questions that wait for the person. */
export function useTitle(name?: string) {
  const { length } = useQuestions()
  useEffect(() => {
    const app = name ? `${name} – Miniaturist` : "Miniaturist"
    document.title = length > 0 ? `(${length}) ${app}` : app
  }, [name, length])
}
