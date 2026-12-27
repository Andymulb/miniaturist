import { useId } from "react"

import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useDraft } from "./draft"
import { Overwritten } from "./overwritten"

interface TextFieldProps {
  label: string
  value: string
  maxLength: number
  onChange: (value: string) => unknown
}

/** A line of text that counts as soon as somebody presses Return or leaves the field. It is never empty. */
export function TextField({ label, value, maxLength, onChange }: TextFieldProps) {
  const id = useId()
  const { text, isOverwritten, type, drop, finish } = useDraft({ value, send: onChange })
  return (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Input
        id={id}
        value={text}
        maxLength={maxLength}
        autoComplete="off"
        onChange={(event) => type(event.target.value)}
        onBlur={() => finish(false)}
        onKeyDown={({ key }) => {
          if (key === "Enter") finish(true)
          if (key === "Escape") drop()
        }}
      />
      {isOverwritten && <Overwritten value={value} />}
    </Field>
  )
}
