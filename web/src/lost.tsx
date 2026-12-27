import { useId, useState, type FormEvent } from "react"

import { signIn } from "@/api"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Input } from "@/components/ui/input"
import { Command } from "@/parts/command"
import { useTexts } from "@/texts"

/** The engine isn't there, or it doesn't know this page. As soon as that changes, the page goes on by itself. */
export function Lost({ state, isRemote }: { state: "ended" | "no_key"; isRemote: boolean }) {
  const { lost } = useTexts().common
  const isEnded = state === "ended"
  const words = isRemote ? lost.remote : lost
  return (
    <div role="alertdialog" aria-labelledby="lost" className="fixed inset-0 z-40 grid place-items-center p-6">
      <Card className="w-full max-w-md shadow-lg">
        <CardHeader>
          <CardTitle id="lost" className="text-xl">
            {isEnded ? words.ended : words.noKey}
          </CardTitle>
          <CardDescription className="text-pretty">{isEnded ? words.endedWhy : words.noKeyWhy}</CardDescription>
        </CardHeader>
        {!isRemote && (
          <CardContent className="space-y-2">
            <p>{lost.typeThis}</p>
            <Command autoFocus>miniaturist</Command>
          </CardContent>
        )}
        {isRemote && !isEnded && (
          <CardContent>
            <Password />
          </CardContent>
        )}
      </Card>
    </div>
  )
}

function Password() {
  const { remote } = useTexts().common.lost
  const id = useId()
  const [text, setText] = useState("")
  const [problem, setProblem] = useState("")
  const enter = async (event: FormEvent) => {
    event.preventDefault()
    setProblem("")
    // However somebody writes it, a password has only small letters and digits.
    const isRight = await signIn(text.toLowerCase().replace(/[^a-z0-9]/g, "")).catch(() => undefined)
    if (!isRight) setProblem(isRight === false ? remote.wrong : remote.endedWhy)
  }
  return (
    <form onSubmit={enter} className="space-y-2">
      <div className="flex gap-2">
        <Input
          id={id}
          aria-label={remote.password}
          aria-invalid={!!problem}
          aria-describedby={`${id}-problem`}
          autoFocus
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          className="font-mono"
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
        <Button type="submit">{remote.enter}</Button>
      </div>
      <p id={`${id}-problem`} role="status" className="text-xs text-pretty text-destructive">
        {problem}
      </p>
    </form>
  )
}
