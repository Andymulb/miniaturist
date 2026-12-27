import { Slider as SliderPrimitive } from "@base-ui/react/slider"
import { cn } from "cn"
import { useEffect, useRef, type PointerEvent as PointerEventOfReact, type SyntheticEvent } from "react"

function Slider({
  className,
  defaultValue,
  value,
  min = 0,
  max = 100,
  "aria-label": label,
  onValueChange,
  ...props
}: SliderPrimitive.Root.Props) {
  const { ref, isSliding, onStart } = useSideways()
  const _values = Array.isArray(value)
    ? value
    : Array.isArray(defaultValue)
      ? defaultValue
      : [min, max]

  return (
    <SliderPrimitive.Root
      className={cn("data-horizontal:w-full data-vertical:h-full", className)}
      data-slot="slider"
      defaultValue={defaultValue}
      value={value}
      min={min}
      max={max}
      thumbAlignment="edge"
      ref={ref}
      onTouchStartCapture={leaveToPage}
      onPointerDownCapture={onStart}
      onValueChange={(value, details) => {
        if (details.reason === "drag" && !isSliding()) details.cancel()
        else onValueChange?.(value, details)
      }}
      {...props}
    >
      <SliderPrimitive.Control className="relative flex w-full touch:h-11 touch-pan-y items-center select-none data-disabled:opacity-50 data-vertical:h-full data-vertical:min-h-40 data-vertical:w-auto data-vertical:flex-col">
        <SliderPrimitive.Track
          data-slot="slider-track"
          className="relative grow overflow-hidden rounded-full bg-muted select-none data-horizontal:h-1 data-horizontal:w-full data-vertical:h-full data-vertical:w-1"
        >
          <SliderPrimitive.Indicator
            data-slot="slider-range"
            className={cn("bg-primary select-none data-horizontal:h-full data-vertical:w-full", min < 0 && "bg-transparent")}
          />
        </SliderPrimitive.Track>
        {Array.from({ length: _values.length }, (_, index) => (
          <SliderPrimitive.Thumb
            data-slot="slider-thumb"
            key={index}
            aria-label={label}
            className="relative block size-3 touch:size-5 shrink-0 rounded-full border border-ring bg-white ring-ring/50 transition-[color,box-shadow] select-none after:absolute after:-inset-2 touch:after:-inset-3 hover:ring-3 focus-visible:ring-3 focus-visible:ring-ring focus-visible:outline-hidden active:ring-3 disabled:pointer-events-none disabled:opacity-50"
          />
        ))}
      </SliderPrimitive.Control>
    </SliderPrimitive.Root>
  )
}

/** Away from the thumb, a finger scrolls the page, as on every phone. */
const leaveToPage = (event: SyntheticEvent) => {
  if (!(event.target as Element).closest("[data-slot=slider-thumb]")) event.stopPropagation()
}

/** A finger moves this many pixels before anybody can tell where it goes. */
const CLEAR = 3

/** On the thumb, a finger only slides if it begins sideways. Then the page doesn't scroll any more. */
function useSideways() {
  const ref = useRef<HTMLDivElement>(null)
  const from = useRef<{ x: number; y: number } | null>(null)
  const isSliding = useRef(true)
  useEffect(() => {
    const element = ref.current!
    const decide = ({ clientX, clientY }: PointerEvent) => {
      if (!from.current) return
      const [right, down] = [clientX - from.current.x, clientY - from.current.y].map(Math.abs)
      if (Math.max(right, down) < CLEAR) return
      isSliding.current = right > down
      from.current = null
    }
    const hold = (event: TouchEvent) => isSliding.current && event.cancelable && event.preventDefault()
    element.addEventListener("pointermove", decide)
    element.addEventListener("touchmove", hold, { passive: false })
    return () => {
      element.removeEventListener("pointermove", decide)
      element.removeEventListener("touchmove", hold)
    }
  }, [])
  const onStart = (event: PointerEventOfReact) => {
    const isTouch = event.pointerType === "touch"
    if (isTouch) leaveToPage(event)
    from.current = isTouch ? { x: event.clientX, y: event.clientY } : null
    isSliding.current = !isTouch
  }
  return { ref, onStart, isSliding: () => isSliding.current }
}

export { Slider }
