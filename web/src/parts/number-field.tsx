import { cn } from "cn"
import { useId, type ReactNode } from "react"

import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { InputGroup, InputGroupAddon, InputGroupInput, InputGroupText } from "@/components/ui/input-group"
import { useTexts } from "@/texts"
import { parseNumber } from "@/texts/formats"
import { direction } from "./direction"
import { useDraft } from "./draft"
import { Overwritten } from "./overwritten"

interface NumberFieldProps {
  label: string
  /** In full, for people who can't see what stands around the field. */
  name?: string
  /** Behind the number, such as "mm". */
  unit: string
  /** What is true now. */
  value: number
  hint?: string
  onChange: (value: number) => unknown
  /** The label stands beside the number and not above it. */
  isBeside?: boolean
  /** The app has set the number by itself. */
  isQuiet?: boolean
  /** The number can be below zero. The keys for numbers on a phone have no minus, so it gets all of them. */
  isSigned?: boolean
  /** Buttons beside the number. */
  children?: ReactNode
}

/** 270° is the same as -90°. */
const read = (text: string, unit: string) => {
  const value = parseNumber(text)
  return value !== undefined && unit === "°" ? direction(value) : value
}

/**
 * A number that counts as soon as somebody presses Return or leaves the field. The engine knows what is possible, so
 * whatever is a number goes there.
 */
export function NumberField({
  label,
  name,
  unit,
  value,
  hint,
  onChange,
  isBeside,
  isQuiet,
  isSigned,
  children,
}: NumberFieldProps) {
  const { number } = useTexts()
  const id = useId()
  const isNumber = (text: string) => read(text, unit) !== undefined
  const { text, isOverwritten, type, drop, finish } = useDraft({
    value: number(value),
    send: (text) => onChange(read(text, unit)!),
    isValid: isNumber,
    // The page shows one decimal place. Whoever types more of them hasn't been overwritten by the rest.
    isSame: (typed, shown) => number(read(typed, unit) ?? NaN) === shown,
  })
  return (
    <Field orientation={isBeside ? "horizontal" : "vertical"} className={cn(isBeside && "flex-wrap")}>
      <FieldLabel htmlFor={id} className={cn(isBeside && "min-w-0 flex-1! font-normal")}>
        {label}
      </FieldLabel>
      <div className={cn("flex gap-2", isBeside && "w-24")}>
        <InputGroup>
          <InputGroupInput
            id={id}
            inputMode={isSigned ? "text" : "decimal"}
            autoComplete="off"
            value={text}
            aria-label={name}
            className={cn(isQuiet && "text-muted-foreground focus:text-foreground")}
            aria-invalid={text !== "" && !isNumber(text)}
            onChange={(event) => type(event.target.value)}
            // Whoever comes here wants another number. Safari puts its cursor there only after this.
            onFocus={({ target }) => requestAnimationFrame(() => target.select())}
            onBlur={() => finish(false)}
            onKeyDown={({ key }) => {
              if (key === "Enter") finish(true)
              if (key === "Escape") drop()
            }}
          />
          <InputGroupAddon align="inline-end">
            <InputGroupText>{unit}</InputGroupText>
          </InputGroupAddon>
        </InputGroup>
        {children}
      </div>
      {isOverwritten ? (
        <Overwritten value={unit === "°" ? `${number(value)}°` : `${number(value)} ${unit}`} />
      ) : (
        hint && <FieldDescription className="text-xs">{hint}</FieldDescription>
      )}
    </Field>
  )
}
