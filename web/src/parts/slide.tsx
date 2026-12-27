import { useEffect, useRef } from "react"

import { Slider } from "@/components/ui/slider"
import { NumberField } from "./number-field"

interface SlideProps {
  label: string
  unit: string
  value: number
  min: number
  max: number
  step: number
  isQuiet?: boolean
  /** Hears every value on the way. */
  onSlide: (value: number) => void
  /** The hand lets go, and the last value counts. */
  onSettle: () => void
  /** The system has taken the hand away, for example to scroll. Nothing counts. */
  onCancel: () => void
  /** A number that somebody has typed counts at once. */
  onType: (value: number) => unknown
}

/** After this time without a key, the keyboard has let go. */
const KEYS_MS = 500

/** A slider with its number beside it. One pull is one change, and so is one row of arrow keys. */
export function Slide({ label, unit, value, isQuiet, onSlide, onSettle, onCancel, onType, ...range }: SlideProps) {
  const waiting = useRef<number>(undefined)
  const settle = useRef(onSettle)
  settle.current = onSettle
  const finish = () => {
    if (waiting.current === undefined) return
    clearTimeout(waiting.current)
    waiting.current = undefined
    settle.current()
  }
  // Whoever goes on before that means the value, too.
  useEffect(() => finish, [])
  return (
    <div className="flex items-center gap-3">
      <span aria-hidden className="w-25 shrink-0 text-sm leading-4">
        {label}
      </span>
      <Slider
        aria-label={label}
        className="min-w-0 flex-1"
        value={[value]}
        onValueChange={(next) => onSlide((next as number[])[0])}
        onValueCommitted={(_, { reason, event }) => {
          clearTimeout(waiting.current)
          if (event.type.endsWith("cancel")) return onCancel()
          waiting.current = window.setTimeout(finish, reason === "keyboard" ? KEYS_MS : 0)
        }}
        onBlur={finish}
        {...range}
      />
      <div className="w-20 shrink-0 [&_[data-slot=field-label]]:sr-only">
        <NumberField
          label={label}
          unit={unit}
          value={value}
          isQuiet={isQuiet}
          isSigned={range.min < 0}
          onChange={onType}
        />
      </div>
    </div>
  )
}
