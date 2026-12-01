import { useEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent } from 'react'

const MIN = 220
const MAX = 720
/** The page keeps at least this much. */
const PAGE = 360
const DEFAULTS = { left: 300, right: 340 }
type Side = keyof typeof DEFAULTS
export type Widths = Record<Side, number>

const KEY = 'redactor.columns'
const fit = (w: number) => Math.round(Math.min(MAX, Math.max(MIN, w)))

function load(): Widths {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '{}')
    const one = (s: Side) => (Number.isFinite(v[s]) ? fit(v[s]) : DEFAULTS[s])
    return { left: one('left'), right: one('right') }
  } catch {
    return DEFAULTS
  }
}

/** The side columns' widths, remembered in this browser. */
export function useColumns() {
  const [widths, setWidths] = useState(load)
  useEffect(() => {
    try {
      localStorage.setItem(KEY, JSON.stringify(widths))
    } catch {
      // Not remembered, then.
    }
  }, [widths])
  const set = (side: Side, w: number) =>
    setWidths((old) => {
      const other = side === 'left' ? old.right : old.left
      return { ...old, [side]: fit(Math.min(w, Math.max(MIN, window.innerWidth - other - PAGE))) }
    })
  const style = { '--left': `${widths.left}px`, '--right': `${widths.right}px` } as CSSProperties
  return { widths, set, style }
}

export function Splitter({ side, widths, set }: { side: Side; widths: Widths; set: (s: Side, w: number) => void }) {
  const start = useRef<{ x: number; w: number } | null>(null)
  const out = side === 'left' ? 1 : -1
  return (
    <div
      className="splitter"
      role="separator"
      aria-orientation="vertical"
      aria-label={side === 'left' ? 'Width of the Documents column' : 'Width of the Found column'}
      aria-valuenow={widths[side]}
      aria-valuemin={MIN}
      aria-valuemax={MAX}
      tabIndex={0}
      title="Drag to resize, double-click to reset"
      onPointerDown={(e: PointerEvent) => {
        if (e.button !== 0) return
        e.preventDefault()
        e.currentTarget.setPointerCapture(e.pointerId)
        // From what is shown, which a small window may have narrowed.
        const column = side === 'left' ? e.currentTarget.previousElementSibling : e.currentTarget.nextElementSibling
        start.current = { x: e.clientX, w: column?.getBoundingClientRect().width ?? widths[side] }
      }}
      onPointerMove={(e) => {
        if (start.current) set(side, start.current.w + out * (e.clientX - start.current.x))
      }}
      onPointerUp={() => (start.current = null)}
      onPointerCancel={() => (start.current = null)}
      onDoubleClick={() => set(side, DEFAULTS[side])}
      onKeyDown={(e: KeyboardEvent) => {
        const step = e.key === 'ArrowRight' ? 16 : e.key === 'ArrowLeft' ? -16 : 0
        if (!step) return
        e.preventDefault()
        set(side, widths[side] + out * step)
      }}
    />
  )
}
