import { useCallback, useEffect, useRef, useState } from 'react'
import { call, getJson, inApp, onWindows, upload, type Settings, type Snapshot, type State } from './api'
import { Setup } from './Setup'
import { Viewer, type Focus } from './Viewer'
import { Review } from './Review'
import { Splitter, useColumns } from './Splitter'
import { Help } from './Help'
import { StatusBar } from './StatusBar'

export function App() {
  const [snap, setSnap] = useState<Snapshot | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [docId, setDocId] = useState<number | null>(null)
  const [focus, setFocus] = useState<Focus | null>(null)
  const [view, setView] = useState<'original' | 'result' | 'text'>('original')
  const [drop, setDrop] = useState(false)
  const [help, setHelp] = useState(false)
  const inFlight = useRef(false)
  // Settings are sent whole and one after another, so a quick second change, or a search, can't
  // run ahead of an edit or undo it.
  const wanted = useRef<Settings | null>(null)
  const sending = useRef<Promise<unknown>>(Promise.resolve())
  const generation = useRef(0)
  const columns = useColumns()

  const refresh = useCallback(async () => {
    if (inFlight.current) return
    inFlight.current = true
    try {
      const asked = generation.current
      const now = await getJson<Snapshot>('/state')
      // An answer from before the latest change is out of date.
      if (asked === generation.current) setSnap(wanted.current ? { ...now, settings: wanted.current } : now)
    } catch (e) {
      setProblem(String((e as Error).message))
    } finally {
      inFlight.current = false
    }
  }, [])

  const busy = !!snap?.job || !!snap?.docs.some((d) => !d.ready && !d.error)
  useEffect(() => {
    refresh()
    const t = setInterval(refresh, busy ? 500 : 2500)
    return () => clearInterval(t)
  }, [refresh, busy])

  const act = useCallback(
    async (f: () => Promise<unknown>) => {
      try {
        setProblem(null)
        await sending.current
        await f()
      } catch (e) {
        setProblem(String((e as Error).message))
      }
      generation.current++
      inFlight.current = false
      await refresh()
    },
    [refresh],
  )

  const setSettings = (part: Partial<Settings>) => {
    if (!snap) return
    const next = { ...(wanted.current ?? snap.settings), ...part }
    wanted.current = next
    setSnap({ ...snap, settings: next })
    const sent = sending.current.then(() => call('PUT', '/settings', next))
    sending.current = sent
      .catch((e) => setProblem(String((e as Error).message)))
      .then(() => {
        if (wanted.current === next) wanted.current = null
        generation.current++
        inFlight.current = false
        return refresh()
      })
  }

  const addFiles = (files: Iterable<File>) =>
    act(async () => {
      for (const f of files) await upload(f)
    })

  const doc = snap?.docs.find((d) => d.id === docId) ?? snap?.docs[0] ?? null
  const result = snap?.exports.find((e) => e.doc === doc?.id && e.current) ?? null
  const shown = result ? view : 'original'

  // The Mac app's Help menu, and F1 on Windows (which has no menu).
  useEffect(() => {
    const show = () => setHelp(true)
    const key = (e: KeyboardEvent) => {
      if (onWindows && e.key === 'F1') {
        e.preventDefault()
        show()
      }
    }
    window.addEventListener('roberto-help', show)
    window.addEventListener('keydown', key)
    return () => {
      window.removeEventListener('roberto-help', show)
      window.removeEventListener('keydown', key)
    }
  }, [])

  // Show the result once there is a new one.
  const hadResult = useRef(false)
  useEffect(() => {
    if (result && !hadResult.current) setView('result')
    hadResult.current = !!result
  }, [result])

  if (!snap) {
    return <div className="starting" data-tauri-drag-region="deep">{problem ?? 'Starting…'}</div>
  }

  const setStates = (ids: number[], state: State) =>
    act(() => call('POST', '/matches/state', { ids, state }))

  return (
    <div
      className={'app' + (drop ? ' dropping' : '')}
      onDragOver={(e) => {
        e.preventDefault()
        setDrop(true)
      }}
      onDragLeave={(e) => e.currentTarget === e.target && setDrop(false)}
      onDrop={(e) => {
        e.preventDefault()
        setDrop(false)
        addFiles(e.dataTransfer.files)
      }}
    >
      {/* The Mac app's title bar: the window's own buttons are drawn over it. Windows draws its own above,
          with the name, so there the bar has only Start over. */}
      <header className={inApp && !onWindows ? 'in-app' : ''} data-tauri-drag-region={inApp && !onWindows ? 'deep' : undefined}>
        {!(inApp && onWindows) && <h1>Roberto</h1>}
        <span className="grow" />
        <StartOver onYes={() => act(() => call('POST', '/reset'))} />
      </header>
      {(problem || snap.error) && (
        <div className="problem" role="alert">
          {problem ?? snap.error}
          {problem && (
            <button className="plain" onClick={() => setProblem(null)}>
              Dismiss
            </button>
          )}
        </div>
      )}
      <main style={columns.style}>
        <Setup
          snap={snap}
          doc={doc}
          busy={busy}
          onSelect={(id) => {
            setDocId(id)
            setFocus(null)
          }}
          onFiles={addFiles}
          onSettings={setSettings}
          act={act}
        />
        <Splitter side="left" widths={columns.widths} set={columns.set} />
        <Viewer
          snap={snap}
          doc={doc}
          result={result}
          view={shown}
          onView={setView}
          focus={focus}
          onFocus={setFocus}
          onStates={setStates}
          act={act}
          onFiles={addFiles}
        />
        <Splitter side="right" widths={columns.widths} set={columns.set} />
        <Review
          snap={snap}
          busy={busy}
          focus={focus}
          onFocus={(f) => {
            setDocId(f.doc)
            setView('original')
            setFocus(f)
          }}
          onStates={setStates}
          act={act}
        />
      </main>
      <StatusBar snap={snap} onHelp={() => setHelp(true)} />
      {help && <Help version={snap.version} onClose={() => setHelp(false)} />}
    </div>
  )
}

/** Asks in place: the app's window has no confirm(). */
function StartOver({ onYes }: { onYes: () => void }) {
  const [asking, setAsking] = useState(false)
  if (!asking) return <button className="plain" onClick={() => setAsking(true)}>Start over</button>
  return (
    <span className="asking">
      Remove all documents and decisions?
      <button onClick={() => { setAsking(false); onYes() }}>Remove</button>
      <button autoFocus onClick={() => setAsking(false)}>Cancel</button>
    </span>
  )
}
