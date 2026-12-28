import * as React from "react"

/** Always holds the newest value. Lets rows of a long list keep the same handler, so only the ones that change get drawn again. */
export function useLatest<T>(value: T) {
  const ref = React.useRef(value)
  React.useLayoutEffect(() => {
    ref.current = value
  })
  return ref
}
