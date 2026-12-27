import { useEffect, useState } from "react"

/** True as soon as something lasts longer than a moment. An undo takes 10 ms, and a flash of other words helps nobody. */
export function useLasting(isOn: boolean, moment = 200): boolean {
  const [isLong, setLong] = useState(false)
  useEffect(() => {
    if (!isOn) return setLong(false)
    const timer = setTimeout(() => setLong(true), moment)
    return () => clearTimeout(timer)
  }, [isOn, moment])
  return isLong
}
