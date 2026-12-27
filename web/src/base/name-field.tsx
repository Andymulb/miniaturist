import { useEffect, useId } from "react"

import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useDraft } from "@/parts/draft"
import { Overwritten } from "@/parts/overwritten"
import { useBench } from "@/project/bench"
import { useTexts } from "@/texts"

/** The engine takes no longer names. */
const LONGEST = 100

/**
 * The name on the base. As long as nobody has written one, the field is as empty as the base. What somebody types counts
 * with Return, or as soon as they go on.
 */
export function NameField() {
  const { facts, change, refused, beforeLeaving } = useBench()
  const { base } = useTexts()
  const id = useId()
  const { name } = facts.recipe.base
  const { text, isOverwritten, isOpen, type, drop, finish } = useDraft({
    value: name,
    send: (name) => change("set_base", { name }),
    isValid: () => true,
  })
  useEffect(() => {
    beforeLeaving.current = isOpen ? () => finish(true) : null
    return () => void (beforeLeaving.current = null)
  })
  const isWritten = text.trim() === name
  const isWrong = refused?.why.refusal === "no_room_for_name" || refused?.why.refusal === "letter_missing"
  return (
    <Field>
      <FieldLabel htmlFor={id}>{base.name}</FieldLabel>
      <div className="flex gap-2">
        <Input
          id={id}
          value={text}
          maxLength={LONGEST}
          autoComplete="off"
          aria-invalid={isWrong}
          onChange={(event) => type(event.target.value)}
          onKeyDown={({ key }) => {
            if (key === "Enter") finish(true)
            if (key === "Escape") drop()
          }}
        />
        <Button variant="outline" disabled={isWritten} onClick={() => finish(true)}>
          {text.trim() === "" && name !== "" ? base.takeOff : base.write}
        </Button>
      </div>
      {isOverwritten ? (
        <Overwritten value={name} />
      ) : (
        !isWritten && text.trim() !== "" && <FieldDescription className="text-xs">{base.notWritten}</FieldDescription>
      )}
    </Field>
  )
}
