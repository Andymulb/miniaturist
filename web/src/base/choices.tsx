import { cn } from "cn"
import { useId, type ComponentProps, type CSSProperties, type ReactNode } from "react"

import { Field, FieldTitle } from "@/components/ui/field"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import type { BaseShape, Font } from "@/engine"
import { useTexts } from "@/texts"

interface ChoiceProps<T extends string> {
  value: T
  onChange: (value: T) => unknown
}

/** The shapes, seen from above. */
const OUTLINES: Record<BaseShape, ReactNode> = {
  oval: <ellipse cx="14" cy="9" rx="12.5" ry="7" />,
  round: <circle cx="14" cy="9" r="7.5" />,
  rectangle: <rect x="1.5" y="2" width="25" height="14" rx="3" />,
  none: <path d="M7 2 21 16M21 2 7 16" />,
}

export function Shapes({ value, onChange }: ChoiceProps<BaseShape>) {
  const { base } = useTexts()
  return (
    <Choice title={base.shape} value={value} onChange={onChange} className="grid-cols-4">
      {(Object.keys(OUTLINES) as BaseShape[]).map((shape) => (
        <Option key={shape} value={shape} className="h-14 touch:h-14 flex-col gap-1.5 px-1 text-2xs xl:text-xs">
          {/* Without a class "size-…", the group would make it as small as an icon. */}
          <svg
            aria-hidden
            viewBox="0 0 28 18"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
            className="size-auto h-4.5 w-7"
          >
            {OUTLINES[shape]}
          </svg>
          {base.shapes[shape]}
        </Option>
      ))}
    </Choice>
  )
}

/** The files and weights that the engine writes with. */
const TYPEFACES: Record<Font, CSSProperties> = {
  script: { fontFamily: "Pacifico", fontWeight: 400 },
  sans: { fontFamily: "Rubik", fontWeight: 600 },
  serif: { fontFamily: "Bitter", fontWeight: 700 },
  round: { fontFamily: "Quicksand", fontWeight: 700 },
}

export function Letters({ value, onChange }: ChoiceProps<Font>) {
  const { base } = useTexts()
  return (
    <Choice title={base.font} value={value} onChange={onChange} className="grid-cols-2">
      {(Object.keys(TYPEFACES) as Font[]).map((font) => (
        <Option key={font} value={font} className="h-10 text-base" style={TYPEFACES[font]}>
          {base.fonts[font]}
        </Option>
      ))}
    </Choice>
  )
}

function Choice<T extends string>({
  title,
  value,
  onChange,
  className,
  children,
}: ChoiceProps<T> & { title: string; className: string; children: ReactNode }) {
  const id = useId()
  return (
    <Field>
      <FieldTitle id={id}>{title}</FieldTitle>
      <ToggleGroup
        aria-labelledby={id}
        variant="outline"
        className={cn("grid w-full gap-1.5", className)}
        value={[value]}
        onValueChange={([value]) => value && onChange(value as T)}
      >
        {children}
      </ToggleGroup>
    </Field>
  )
}

function Option({ className, ...props }: ComponentProps<typeof ToggleGroupItem> & { className: string }) {
  return (
    <ToggleGroupItem
      className={cn("border-border aria-pressed:border-primary aria-pressed:bg-accent dark:border-input", className)}
      {...props}
    />
  )
}
