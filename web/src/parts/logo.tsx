import { cn } from "cn"

/**
 * The mark: an M whose left leg is a ruler. It is 14 squares wide and high, so its edges are sharp at 14, 28 or 56 pixels.
 * The same drawing is in `public/icon.svg` and, for README.md, in `assets/`.
 */
export function Logo({ className }: { className?: string }) {
  return (
    <svg aria-hidden viewBox="4 4 56 56" className={cn("shrink-0", className)}>
      <path className="fill-foreground" d="M44 4H60V60H44V28L32 44 20 28V4L32 20Z" />
      <path
        className="fill-primary"
        d="M4 4H20V60H4V52H12V48H4V44H8V40H4V36H12V32H4V28H8V24H4V20H12V16H4Z"
      />
    </svg>
  )
}
