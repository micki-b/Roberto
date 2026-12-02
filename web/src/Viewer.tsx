import { useCallback, useEffect, useRef, useState, type PointerEvent } from 'react'
import { blobUrl, call, command, getJson, shortcut, type Doc, type Export, type Match, type Rect, type Snapshot, type State } from './api'
import { kindName, masked } from './kinds'

/** What was clicked last; `onPage` when that was on the page, which the list then follows. */
export interface Focus { doc: number; page: number; match: number; at: number; onPage?: boolean }

interface Props {
  snap: Snapshot
  doc: Doc | null
  result: Export | null
  view: 'original' | 'result' | 'text'
  onView: (v: 'original' | 'result' | 'text') => void
  focus: Focus | null
  onFocus: (f: Focus | null) => void
  onStates: (ids: number[], s: State) => void
  act: (f: () => Promise<unknown>) => Promise<void>
  onFiles: (f: Iterable<File>) => void
}

/** Zoom stays within these; the buttons and ⌘+ and ⌘− (Ctrl on Windows) go in steps. */
const ZOOM = { min: 0.5, max: 3, step: 0.25 }
const clamp = (z: number) => Math.min(ZOOM.max, Math.max(ZOOM.min, z))
/** Screen pixels per point of the page at 100%. */
const PX = 1.25

export function Viewer(p: Props) {
  const { snap, doc, result, view } = p
  const [zoom, setZoom] = useState(1)
  const [drawing, setDrawing] = useState(false)
  const held = useDrawKeys()
  const pick = useRef<HTMLInputElement>(null)
  const pages = useRef<HTMLDivElement>(null)
  const step = useCallback((by: number) => setZoom((z) => clamp(z + by * ZOOM.step)), [])
  useZoomKeys(!!doc && view !== 'text', step)

  // The widest page fills the viewer, rounded down to 10%.
  const fit = () => {
    const el = pages.current
    if (!el || !doc?.pages.length) return
    const style = getComputedStyle(el)
    const room = el.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight)
    const widest = Math.max(...doc.pages.map((pg) => pg.width))
    setZoom(clamp(Math.floor((room / (widest * PX)) * 10) / 10))
  }

  if (!doc) {
    return (
      <div className="viewer empty">
        <div>
          <button className="welcome-owl" onClick={() => pick.current?.click()}>
            <img src="/roberto-owl.png" alt="" width={150} height={154} />
            <span>Add PDFs…</span>
          </button>
          <p className="quiet">Redact your PDFs before sharing, printing or uploading.</p>
          <p className="quiet">Drop them here, or add them on the left. Originals aren’t changed.</p>
          <input ref={pick} type="file" accept="application/pdf,.pdf" multiple hidden
            onChange={(e) => e.target.files && p.onFiles(Array.from(e.target.files))} />
        </div>
      </div>
    )
  }
  const matches = snap.matches.filter((m) => m.doc === doc.id)
  return (
    <div className="viewer">
      <div className="bar">
        <div className="tabs" role="tablist">
          {([['original', 'Review'], ['result', 'Result'], ['text', 'Text a model sees']] as const).map(([v, n]) => (
            <button key={v} role="tab" aria-selected={view === v} disabled={v !== 'original' && !result} onClick={() => p.onView(v)}>{n}</button>
          ))}
        </div>
        <span className="grow" />
        {view === 'original' && (
          <button aria-pressed={drawing} className={drawing ? 'primary' : ''} onClick={() => setDrawing(!drawing)}>
            {drawing ? 'Done drawing' : 'Draw boxes'}
          </button>
        )}
        {view !== 'text' && (
          <span className="zoom">
            <button aria-label="Smaller" title={`Smaller (${shortcut('−')})`} onClick={() => step(-1)}>−</button>
            <span title="Double-click to fit the width" onDoubleClick={fit}>{Math.round(zoom * 100)}%</span>
            <button aria-label="Larger" title={`Larger (${shortcut('+')})`} onClick={() => step(1)}>+</button>
          </span>
        )}
      </div>
      {view === 'original' && (
        <p className="hint quiet small">
          <b>Click</b> redact or keep · <b>Shift-click</b> keep · <b>Control-Shift-drag</b> redact an area
        </p>
      )}
      {view === 'text' ? (
        <ResultText doc={doc.id} />
      ) : (
        <div ref={pages} className="pages">
          {doc.pages.map((pg, i) => (
            <PageView key={`${doc.id}-${i}`} {...p} doc={doc} index={i} width={pg.width} height={pg.height} zoom={zoom}
              drawing={(drawing || held) && view === 'original'} matches={matches.filter((m) => m.page === i)} />
          ))}
          {!doc.ready && <p className="quiet center">{doc.error ?? 'Reading the document…'}</p>}
        </div>
      )}
    </div>
  )
}

/** ⌘+ (or ⌘=, without Shift) and ⌘− (Ctrl on Windows), while there are pages to zoom. */
function useZoomKeys(on: boolean, step: (by: number) => void) {
  useEffect(() => {
    if (!on) return
    const keys = (e: KeyboardEvent) => {
      const by = e.key === '+' || e.key === '=' ? 1 : e.key === '-' ? -1 : 0
      // Not behind the help window.
      if (!by || !command(e) || e.altKey || document.querySelector('dialog[open]')) return
      e.preventDefault()
      step(by)
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  }, [on, step])
}

/** Whether Control and Shift are held: the next drag draws a box. */
function useDrawKeys() {
  const [held, setHeld] = useState(false)
  useEffect(() => {
    const keys = (e: KeyboardEvent) => setHeld(e.ctrlKey && e.shiftKey)
    const off = () => setHeld(false)
    window.addEventListener('keydown', keys)
    window.addEventListener('keyup', keys)
    window.addEventListener('blur', off)
    return () => {
      window.removeEventListener('keydown', keys)
      window.removeEventListener('keyup', keys)
      window.removeEventListener('blur', off)
    }
  }, [])
  return held
}

function ResultText({ doc }: { doc: number }) {
  const [text, setText] = useState<string[] | null>(null)
  useEffect(() => {
    getJson<string[]>(`/exports/${doc}/text`).then(setText, () => setText([]))
  }, [doc])
  return (
    <div className="pages">
      {text?.map((t, i) => (
        <pre key={i} className="text"><b>Page {i + 1}</b>{'\n'}{t || '(no text)'}</pre>
      ))}
    </div>
  )
}

function PageView(p: Props & {
  doc: Doc; index: number; width: number; height: number; zoom: number; drawing: boolean; matches: Match[]
}) {
  const { doc, index, zoom, matches, view, result } = p
  const box = useRef<HTMLDivElement>(null)
  const [near, setNear] = useState(false)
  const [src, setSrc] = useState<string | null>(null)
  const [drag, setDrag] = useState<Rect | null>(null)
  const info = doc.pages[index]

  // Escape gives up on a box being drawn.
  const drawingNow = drag !== null
  useEffect(() => {
    if (!drawingNow) return
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && setDrag(null)
    window.addEventListener('keydown', esc)
    return () => window.removeEventListener('keydown', esc)
  }, [drawingNow])

  useEffect(() => {
    const el = box.current
    if (!el) return
    const o = new IntersectionObserver(([e]) => setNear(e.isIntersecting), { rootMargin: '900px' })
    o.observe(el)
    return () => o.disconnect()
  }, [])

  const path = view === 'result' && result ? `/exports/${doc.id}/pages/${index}/image` : `/docs/${doc.id}/pages/${index}/image`
  useEffect(() => {
    if (!near) return
    let url: string | null = null
    let live = true
    blobUrl(path + `?scale=${Math.min(4, 2 * Math.max(1, zoom))}`).then((u) => {
      if (live) setSrc((url = u))
      else URL.revokeObjectURL(u)
    }, () => {})
    return () => {
      live = false
      setSrc(null)
      if (url) URL.revokeObjectURL(url)
    }
  }, [near, path, zoom])

  useEffect(() => {
    // A click on the page leaves it where it is: what is under the pointer stays there.
    if (p.focus?.doc !== doc.id || p.focus.page !== index || p.focus.onPage) return
    const el = box.current?.querySelector(`[data-match="${p.focus.match}"]`) ?? box.current
    el?.scrollIntoView({ block: 'center', behavior: 'smooth' })
  }, [p.focus, doc.id, index])

  const at = (e: PointerEvent) => {
    const r = box.current!.getBoundingClientRect()
    return { x: ((e.clientX - r.left) / r.width) * p.width, y: ((e.clientY - r.top) / r.height) * p.height }
  }
  const pct = (r: Rect) => ({
    left: `${(r.x0 / p.width) * 100}%`, top: `${(r.y0 / p.height) * 100}%`,
    width: `${((r.x1 - r.x0) / p.width) * 100}%`, height: `${((r.y1 - r.y0) / p.height) * 100}%`,
  })
  const norm = (r: Rect): Rect => ({
    x0: Math.min(r.x0, r.x1), y0: Math.min(r.y0, r.y1), x1: Math.max(r.x0, r.x1), y1: Math.max(r.y0, r.y1),
  })

  return (
    <figure>
      <figcaption className="quiet">
        Page {index + 1}{info.scanned && ' · read from its picture'}
        {info.problem && (
          <label className="warn">
            <input type="checkbox" checked={info.picture} disabled={p.snap.settings.picturesOnly}
              onChange={(e) => {
                // Read now: by the time `act` sends it, React has set the box back.
                const on = e.target.checked
                return p.act(() => call('PUT', `/docs/${doc.id}/pages/${index}/picture`, { on }))
              }} />
            Has {info.problem}. Export this page as a picture
          </label>
        )}
      </figcaption>
      <div ref={box} className={'page' + (p.drawing || drag ? ' drawing' : '')}
        style={{ width: p.width * PX * zoom, aspectRatio: `${p.width} / ${p.height}` }}
        onPointerDown={(e) => {
          const keys = e.ctrlKey && e.shiftKey && view === 'original'
          // With Control held, a Mac's main button can count as the other one.
          if (!(p.drawing || keys) || (e.button !== 0 && !(keys && e.button === 2))) return
          e.preventDefault()
          e.currentTarget.setPointerCapture(e.pointerId)
          const { x, y } = at(e)
          setDrag({ x0: x, y0: y, x1: x, y1: y })
        }}
        onPointerMove={(e) => {
          if (!drag) return
          const { x, y } = at(e)
          setDrag({ ...drag, x1: x, y1: y })
        }}
        onPointerCancel={() => setDrag(null)}
        // Control-click opens a menu on a Mac, which would end the drag.
        onContextMenu={(e) => {
          if (drag || (e.ctrlKey && e.shiftKey)) e.preventDefault()
        }}
        onPointerUp={() => {
          if (!drag) return
          const r = norm(drag)
          setDrag(null)
          if (r.x1 - r.x0 > 3 && r.y1 - r.y0 > 3) p.act(() => call('POST', '/matches', { doc: doc.id, page: index, rect: r }))
        }}>
        {src && <img src={src} alt={`Page ${index + 1}`} draggable={false} />}
        {view === 'original' && matches.flatMap((m) =>
          m.rects.map((r, n) => (
            <button key={`${m.id}-${n}`} data-match={m.id} style={pct(r)}
              className={`mark ${m.state}` + (p.focus?.match === m.id ? ' focus' : '')}
              title={`${kindName(m.kind)}: ${masked(m.kind, m.text)}${m.why ? ` (${m.why})` : ''}\nClick to ${m.state === 'accepted' ? 'keep it visible' : 'redact it'}, Shift-click to keep it`}
              onClick={(e) => {
                if (p.drawing || (e.ctrlKey && e.shiftKey)) return
                p.onFocus({ doc: doc.id, page: index, match: m.id, at: Date.now(), onPage: true })
                if (m.source === 'manual') p.act(() => call('DELETE', `/matches/${m.id}`))
                else p.onStates([m.id], e.shiftKey || m.state === 'accepted' ? 'rejected' : 'accepted')
              }} />
          )),
        )}
        {drag && <div className="mark accepted" style={pct(norm(drag))} />}
      </div>
    </figure>
  )
}
