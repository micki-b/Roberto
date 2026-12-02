import { useEffect, useMemo, useRef, useState, type MouseEvent as Click } from 'react'
import { call, command, download, inApp, type Doc, type Match, type Snapshot, type State } from './api'
import { KINDS, kindName, masked } from './kinds'
import type { Focus } from './Viewer'

interface Props {
  snap: Snapshot
  busy: boolean
  focus: Focus | null
  onFocus: (f: Focus) => void
  onStates: (ids: number[], s: State) => Promise<void>
  act: (f: () => Promise<unknown>) => Promise<void>
}

interface Group { id: string; kind: string; text: string; label: string | null; items: Match[] }

/** How a click on a row selects: alone, from the last row to here, or added to the rest. */
type Reach = 'range' | 'toggle'

export function Review(p: Props) {
  const { snap, onStates, focus } = p
  const [filter, setFilter] = useState<'all' | State>('all')
  const [open, setOpen] = useState<Set<string>>(new Set())
  const [marked, setMarked] = useState<Set<number>>(new Set())
  const [undo, setUndo] = useState<{ to: State; before: Map<number, State> } | null>(null)
  const anchor = useRef<string | null>(null)
  const list = useRef<HTMLDivElement>(null)
  /** Opened because of a click on the page: closes with the next one. */
  const [peek, setPeek] = useState<string | null>(null)
  const pending = snap.matches.filter((m) => m.state === 'pending')
  const count = (s: State) => snap.matches.filter((m) => m.state === s).length

  // Types keep their order and rows theirs, so that deciding doesn't move what is being selected.
  const types = useMemo(() => {
    const map = new Map<string, Group>()
    for (const m of snap.matches) {
      if (filter !== 'all' && m.state !== filter) continue
      const id = `${m.kind}|${m.key}`
      const g = map.get(id)
      if (g) {
        g.items.push(m)
        if (m.text.length > g.text.length) g.text = m.text
        g.label ??= m.label
      } else map.set(id, { id, kind: m.kind, text: m.text, label: m.label, items: [m] })
    }
    const order = (k: string) => (KINDS.findIndex((x) => x.kind === k) + KINDS.length + 1) % (KINDS.length + 1)
    const byKind = new Map<string, Group[]>()
    for (const g of map.values()) byKind.set(g.kind, [...(byKind.get(g.kind) ?? []), g])
    return [...byKind.entries()]
      .sort(([x], [y]) => order(x) - order(y))
      .map(([kind, groups]) => ({ kind, groups: groups.sort((x, y) => x.text.localeCompare(y.text)) }))
  }, [snap.matches, filter])
  const groups = types.flatMap((t) => t.groups)

  // Only what is listed can be selected: nothing out of sight is ever changed.
  const listed = groups.flatMap((g) => g.items)
  const chosen = listed.filter((m) => marked.has(m.id))
  const scanning = !!snap.job
  useEffect(() => {
    setMarked(new Set())
    anchor.current = null
  }, [filter, scanning])
  useEffect(() => setUndo(null), [scanning])

  const isOpen = (g: Group) => g.items.length > 1 && (open.has(g.id) || peek === g.id)
  const toggle = (g: Group) => {
    const n = new Set(open)
    if (isOpen(g)) n.delete(g.id)
    else n.add(g.id)
    setOpen(n)
    setPeek(null)
  }

  // The list follows clicks on the page. It shows them; selecting stays a separate step.
  const clicked = focus?.onPage ? snap.matches.find((m) => m.id === focus.match) ?? null : null
  const away = clicked && !listed.includes(clicked) ? clicked : null
  useEffect(() => {
    if (!clicked) return
    const g = groups.find((g) => g.items.includes(clicked))
    setPeek(g && g.items.length > 1 ? g.id : null)
    // After the row has opened. Only the list scrolls, never the page next to it.
    const frame = requestAnimationFrame(() => {
      const box = list.current
      const row = box?.querySelector('.here')
      if (!box || !row || getComputedStyle(box).overflowY === 'visible') return
      const r = row.getBoundingClientRect()
      const b = box.getBoundingClientRect()
      if (r.top < b.top + 44 || r.bottom > b.bottom) box.scrollTo({ top: box.scrollTop + r.top - b.top - (b.height - r.height) / 2, behavior: 'smooth' })
    })
    return () => cancelAnimationFrame(frame)
  }, [focus?.at, away === null])

  const add = (ids: number[]) => {
    const n = new Set(marked)
    if (ids.every((id) => n.has(id))) ids.forEach((id) => n.delete(id))
    else ids.forEach((id) => n.add(id))
    setMarked(n)
  }
  const rows = groups.flatMap((g) => [
    { row: g.id, ids: g.items.map((m) => m.id) },
    ...(isOpen(g) ? g.items.map((m) => ({ row: `#${m.id}`, ids: [m.id] })) : []),
  ])
  const select = (row: string, ids: number[], reach: Reach) => {
    const from = rows.findIndex((r) => r.row === anchor.current)
    const to = rows.findIndex((r) => r.row === row)
    if (reach === 'range' && from >= 0 && to >= 0) {
      setMarked(new Set(rows.slice(Math.min(from, to), Math.max(from, to) + 1).flatMap((r) => r.ids)))
      return
    }
    anchor.current = row
    add(ids)
  }

  const set = (to: State) => {
    const changing = chosen.filter((m) => m.state !== to)
    if (!changing.length) return
    setUndo({ to, before: new Map(changing.map((m) => [m.id, m.state])) })
    onStates(changing.map((m) => m.id), to)
  }
  // What was decided anew since then stays.
  const undoable = undo ? snap.matches.filter((m) => undo.before.has(m.id) && m.state === undo.to) : []
  const takeBack = async () => {
    if (!undo) return
    setUndo(null)
    for (const s of ['pending', 'accepted', 'rejected'] as const) {
      const ids = undoable.filter((m) => undo.before.get(m.id) === s).map((m) => m.id)
      if (ids.length) await onStates(ids, s)
    }
  }

  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if ((e.target as Element).closest?.('input:not([type=checkbox]), textarea, select')) return
      if (document.querySelector('dialog[open]')) return
      if (e.key === 'Escape') setMarked(new Set())
      else if (e.key === 'a' && command(e) && !e.shiftKey && !e.altKey && !document.querySelector('pre.text')) {
        e.preventDefault()
        setMarked(new Set(listed.map((m) => m.id)))
      }
    }
    window.addEventListener('keydown', keys)
    return () => window.removeEventListener('keydown', keys)
  })

  const nothing = !snap.scannedOnce && snap.matches.length === 0
  return (
    <aside className="review">
      <section>
        <h2>Found</h2>
        {nothing ? (
          <p className="quiet">Nothing yet. Choose what to redact, then search.</p>
        ) : (
          <div className="tabs filters">
            {([['all', `All ${snap.matches.length}`], ['pending', `To decide ${pending.length}`], ['accepted', `Redact ${count('accepted')}`], ['rejected', `Keep ${count('rejected')}`]] as const).map(([f, n]) => (
              <button key={f} aria-selected={filter === f} onClick={() => setFilter(f)}>{n}</button>
            ))}
          </div>
        )}
        {!nothing && (
          <Selection listed={listed} chosen={chosen} types={types} set={set}
            onAll={() => setMarked(new Set(chosen.length === listed.length ? [] : listed.map((m) => m.id)))}
            onNone={() => setMarked(new Set())}
            undo={undo && undoable.length > 0 ? { to: undo.to, n: undoable.length, run: takeBack } : null} />
        )}
      </section>
      {away && (
        <section className="away">
          <p className="quiet small">Clicked on the page: now under {away.state === 'accepted' ? 'Redact' : away.state === 'rejected' ? 'Keep' : 'To decide'}</p>
          <ul className="groups">
            <GroupView g={{ id: 'away', kind: away.kind, text: away.text, label: away.label, items: [away] }} open={false} {...p} />
          </ul>
        </section>
      )}
      <div ref={list} className={'scroll found' + (chosen.length ? ' selecting' : '')}>
        {types.map((t) => {
          const ids = t.groups.flatMap((g) => g.items.map((m) => m.id))
          const left = t.groups.filter((g) => g.items.some((m) => m.state === 'pending')).length
          return (
            <div key={t.kind}>
              <label className="type">
                <Tick ids={ids} marked={marked} label={`Select all: ${kindName(t.kind)}`} onTick={() => add(ids)} />
                <b>{kindName(t.kind)}</b>
                <span className="quiet">{t.groups.length}</span>
                <span className="grow" />
                {left > 0 && filter !== 'pending' && <span className="warn small">{left} to decide</span>}
              </label>
              <ul className="groups">
                {t.groups.map((g) => (
                  <GroupView key={g.id} g={g} open={isOpen(g)} toggle={() => toggle(g)}
                    pick={{ marked, select, anchor: (row) => { anchor.current = row } }} {...p} />
                ))}
              </ul>
            </div>
          )
        })}
        {snap.scannedOnce && groups.length === 0 && <p className="quiet none">None.</p>}
      </div>
      <footer>
        <Results {...p} />
      </footer>
    </aside>
  )
}

/** Always there, so that the list doesn't move when something is selected. */
function Selection({ listed, chosen, types, set, onAll, onNone, undo }: {
  listed: Match[]; chosen: Match[]; types: { groups: Group[] }[]; set: (s: State) => void
  onAll: () => void; onNone: () => void; undo: { to: State; n: number; run: () => void } | null
}) {
  const ids = chosen.map((m) => m.id).join()
  const [asking, setAsking] = useState<string | null>(null)
  useEffect(() => setAsking(null), [ids])
  const on = new Set(chosen)
  const items = types.flatMap((t) => t.groups).filter((g) => g.items.some((m) => on.has(m))).length
  const keep = () => {
    const numbers = numbersIn(chosen.filter((m) => m.state !== 'rejected'))
    // A wrong Redact hides too much; a wrong Keep lets a number out.
    if (chosen.length > 1 && numbers) setAsking(numbers)
    else set('rejected')
  }
  if (asking !== null && asking) {
    return (
      <div className="selection asks" role="alertdialog" aria-label="Keep numbers visible?"
        onKeyDown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); setAsking(null) } }}>
        {/* The buttons are on their own line, away from the Keep just clicked: a double-click mustn't answer. */}
        <p>Includes {asking}. Keep visible?</p>
        <button onClick={() => { setAsking(null); set('rejected') }}>Keep</button>
        <button autoFocus onClick={() => setAsking(null)}>Cancel</button>
      </div>
    )
  }
  return (
    <div className="selection">
      <label>
        <Tick ids={listed.map((m) => m.id)} marked={new Set(chosen.map((m) => m.id))} label="Select all" onTick={onAll} />
        {!chosen.length && !undo && 'Select all'}
      </label>
      {chosen.length > 0 ? (
        <span className="said">{items} selected{chosen.length !== items && <span className="quiet" title={`${chosen.length} places`}> · {chosen.length} places</span>}</span>
      ) : undo && (
        <span className="said" role="status">{undo.n} set to {undo.to === 'accepted' ? 'Redact' : 'Keep'}</span>
      )}
      {undo && <button className="plain" title={`${undo.n} set to ${undo.to === 'accepted' ? 'Redact' : 'Keep'}`} onClick={undo.run}>Undo</button>}
      <span className="grow" />
      {chosen.length > 0 && (
        <>
          <Choice all={(s) => chosen.every((m) => m.state === s)} set={(s) => (s === 'rejected' ? keep() : set(s))} />
          <button className="x" title="Select none (Esc)" aria-label="Select none" onClick={onNone}>×</button>
        </>
      )}
    </div>
  )
}

/** “2 SSNs and 1 bank account”, counting each number once; never the numbers themselves. */
function numbersIn(ms: Match[]) {
  const seen = new Map<string, Set<string>>()
  for (const m of ms) {
    const what = m.kind === 'bank' ? 'bank number' : m.kind === 'card' ? 'card number' : m.kind === 'ssn' || masked(m.kind, m.text) !== m.text ? 'SSN' : null
    if (what) seen.set(what, (seen.get(what) ?? new Set()).add(m.key))
  }
  return [...seen].map(([what, keys]) => `${keys.size} ${what}${keys.size === 1 ? '' : 's'}`).join(' and ')
}

function Tick({ ids, marked, label, onTick }: { ids: number[]; marked: Set<number>; label: string; onTick: (range: boolean) => void }) {
  const n = ids.filter((id) => marked.has(id)).length
  const all = n > 0 && n === ids.length
  return (
    <input type="checkbox" className="tick" aria-label={label} checked={all} ref={(el) => { if (el) el.indeterminate = n > 0 && !all }}
      onChange={(e) => onTick((e.nativeEvent as MouseEvent).shiftKey)} />
  )
}

/** The page first: what doesn't fit is cut off at the end. */
const place = (m: Match, docs: Doc[]) =>
  [`page ${m.page + 1}`, m.why, docs.length > 1 && docs.find((d) => d.id === m.doc)?.name].filter(Boolean).join(' · ')

function Place({ m, docs, label }: { m: Match; docs: Doc[]; label?: string | null }) {
  const text = place(m, docs)
  return <span className="quiet small name" title={text}>{label && <code>{label}</code>}{label && ' · '}{text}</span>
}

interface Pick {
  marked: Set<number>; select: (row: string, ids: number[], reach: Reach) => void; anchor: (row: string) => void
}

/** Without `pick`, it can't be selected. Opens only if it was found in several places. */
function GroupView({ g, open, toggle, pick, snap, focus, onFocus, onStates }: Props & { g: Group; open: boolean; toggle?: () => void; pick?: Pick }) {
  const [held, setHeld] = useState(false)
  const ids = g.items.map((m) => m.id)
  const hides = g.items.some((m) => masked(m.kind, m.text) !== m.text)
  const shown = (text: string) => (held ? text : masked(g.kind, text))
  const all = (s: State) => g.items.every((m) => m.state === s)
  const several = g.items.length > 1
  /** Shift and Command (Ctrl on Windows) select; a plain click does what the row does, and is where a range begins. */
  const click = (row: string, its: number[], plain: () => void) => (e: Click) => {
    if (pick && e.shiftKey) return pick.select(row, its, 'range')
    if (pick && command(e)) return pick.select(row, its, 'toggle')
    pick?.anchor(row)
    plain()
  }
  const show = (m: Match) => onFocus({ doc: m.doc, page: m.page, match: m.id, at: Date.now() })
  return (
    <li className={(g.items.some((m) => m.state === 'pending') ? 'undecided' : '') + (pick && ids.some((id) => pick.marked.has(id)) ? ' marked' : '')
      + (!open && ids.some((id) => id === focus?.match) ? ' here' : '')}>
      <div className="group">
        {pick && <Tick ids={ids} marked={pick.marked} label={`Select ${masked(g.kind, g.text)}`} onTick={(r) => pick.select(g.id, ids, r ? 'range' : 'toggle')} />}
        <button className="row" aria-expanded={several ? open : undefined} onClick={click(g.id, ids, () => {
          if (several) toggle?.()
          if (!open) show(g.items[0])
        })}>
          <span className="name" title={hides ? undefined : g.text}>{shown(g.text)}</span>
          {several ? (
            <span className="quiet small">{g.items.length}× {g.label && <code>{g.label}</code>}</span>
          ) : (
            <Place m={g.items[0]} docs={snap.docs} label={g.label} />
          )}
        </button>
        {hides && <Hold held={held} set={setHeld} />}
        <Choice all={all} set={(s) => onStates(ids, s)} />
      </div>
      {open && (
        <ul className="items">
          {g.items.map((m) => (
            <li key={m.id} className={focus?.match === m.id ? 'on here' : ''}>
              {pick && <Tick ids={[m.id]} marked={pick.marked} label={`Select ${masked(g.kind, m.text)}, ${place(m, snap.docs)}`} onTick={(r) => pick.select(`#${m.id}`, [m.id], r ? 'range' : 'toggle')} />}
              <button className="row" onClick={click(`#${m.id}`, [m.id], () => show(m))}>
                <span className="name">{shown(m.text)}</span>
                <Place m={m} docs={snap.docs} />
              </button>
              <Choice all={(s) => m.state === s} set={(s) => onStates([m.id], s)} />
            </li>
          ))}
        </ul>
      )}
    </li>
  )
}

/** Shows hidden text only while held; letting go anywhere, or leaving the window, hides it. */
function Hold({ held, set }: { held: boolean; set: (on: boolean) => void }) {
  useEffect(() => {
    if (!held) return
    const off = () => set(false)
    const events = ['pointerup', 'pointercancel', 'keyup', 'blur'] as const
    events.forEach((e) => window.addEventListener(e, off))
    document.addEventListener('visibilitychange', off)
    return () => {
      events.forEach((e) => window.removeEventListener(e, off))
      document.removeEventListener('visibilitychange', off)
    }
  }, [held, set])
  return (
    <button className="plain hold" aria-pressed={held} title="Hold to show the number" aria-label="Hold to show the number"
      onPointerDown={(e) => e.button === 0 && !e.ctrlKey && set(true)}
      onBlur={() => set(false)}
      onContextMenu={(e) => { e.preventDefault(); set(false) }}
      onKeyDown={(e) => (e.key === ' ' || e.key === 'Enter') && set(true)}>Show</button>
  )
}

function Choice({ all, set }: { all: (s: State) => boolean; set: (s: State) => void }) {
  return (
    <span className="choice">
      <button aria-pressed={all('accepted')} onClick={() => set('accepted')}>Redact</button>
      <button aria-pressed={all('rejected')} onClick={() => set('rejected')}>Keep</button>
    </span>
  )
}

const verb = inApp ? 'Save' : 'Download'

function Results({ snap, busy, act }: Props) {
  const current = snap.exports.filter((e) => e.current)
  const good = current.filter((e) => e.ok)
  const failed = current.filter((e) => !e.ok)
  const name = (id: number) => snap.docs.find((d) => d.id === id)?.name ?? ''
  const accepted = snap.matches.filter((m) => m.state === 'accepted').length
  const pendingIds = snap.matches.filter((m) => m.state === 'pending').length
  return (
    <>
      {failed.map((e) => (
        <div key={e.doc} className="problem">
          <b>{name(e.doc)} didn’t pass the check, so it can’t be {inApp ? 'saved' : 'downloaded'}.</b>
          <ul>{e.problems.slice(0, 8).map((x, i) => <li key={i}>{x.page > 0 && `Page ${x.page}: `}{masked('', x.what)}</li>)}</ul>
          Add the text under “Exact text”, draw a box over it, or choose Keep if it may stay; then redact again.
        </div>
      ))}
      {good.length > 0 && (
        <div className="good">
          <b>{good.length === 1 ? 'Redacted and checked.' : `${good.length} documents redacted and checked.`}</b>
          <p className="small">{good.reduce((n, e) => n + e.removed, 0)} places removed. Look through the result before you share it: the check can only look for what was found.</p>
          <div className="downloads">
            {good.map((e, i) => (
              <button key={e.doc} title={name(e.doc)} onClick={() => act(() => download(`/exports/${e.doc}/file`, `redacted-${i + 1}.pdf`))}>
                {verb} redacted-{i + 1}.pdf{inApp && '…'}
              </button>
            ))}
            {good.length > 1 && <button onClick={() => act(() => download('/exports.zip', 'redacted.zip'))}>{verb} all (zip){inApp && '…'}</button>}
          </div>
        </div>
      )}
      {good.length === 0 && snap.blocked && snap.docs.length > 0 && <p className="quiet small">{snap.blocked}</p>}
      <button className={'big' + (!snap.blocked && current.length === 0 ? ' primary' : '')} disabled={busy || !!snap.blocked || accepted + pendingIds === 0}
        onClick={() => act(() => call('POST', '/export'))}>
        {current.length ? 'Redact again' : `Redact ${accepted || ''}`.trim()}
      </button>
    </>
  )
}
