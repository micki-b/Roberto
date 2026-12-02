import { useEffect, useRef, useState } from 'react'
import { call, computer, getJson, keyStore, type Doc, type Settings, type Snapshot, type Style, type Term } from './api'
import { KINDS, TERM_KINDS, isSecret } from './kinds'

interface Props {
  snap: Snapshot
  doc: Doc | null
  busy: boolean
  onSelect: (id: number) => void
  onFiles: (f: Iterable<File>) => void
  onSettings: (part: Partial<Settings>) => void
  act: (f: () => Promise<unknown>) => Promise<void>
}

export function Setup({ snap, doc, busy, onSelect, onFiles, onSettings, act }: Props) {
  const s = snap.settings
  const set = onSettings
  const pick = useRef<HTMLInputElement>(null)
  const ready = snap.docs.length > 0 && snap.docs.every((d) => d.ready)

  return (
    <aside className="setup">
      <div className="scroll">
        <section>
          <h2>Documents</h2>
          <ul className="docs">
            {snap.docs.map((d) => (
              <li key={d.id} className={d.id === doc?.id ? 'on' : ''}>
                <button className="row" onClick={() => onSelect(d.id)}>
                  <span className="name" title={d.name}>{d.name}</span>
                  <span className="quiet">
                    {d.ready
                      ? `${d.pages.length} ${d.pages.length === 1 ? 'page' : 'pages'}`
                      : d.error
                        ? ''
                        : d.progress[1]
                          ? `reading ${d.progress[0]}/${d.progress[1]}`
                          : 'opening…'}
                  </span>
                </button>
                <button className="x" title="Remove from Roberto" aria-label={`Remove ${d.name}`}
                  onClick={() => act(() => call('DELETE', `/docs/${d.id}`))}>×</button>
                {d.error && <p className="bad">{d.error}</p>}
                {d.needsPassword && <Password id={d.id} act={act} />}
                {d.id === doc?.id && d.cleaned.length > 0 && (
                  <p className="quiet small">Cleaned away: {d.cleaned.join(', ')}.</p>
                )}
              </li>
            ))}
          </ul>
          <button onClick={() => pick.current?.click()}>Add PDFs…</button>
          {snap.languages.length > 0 && (
            <label className="language">
              Scanned pages in
              <select value={s.scanLanguage ?? snap.defaultLanguage ?? 'eng'} onChange={(e) => set({ scanLanguage: e.target.value })}>
                <option value="eng">English</option>
                {snap.languages.map((l) => <option key={l.id} value={l.id}>English and {l.name}</option>)}
              </select>
            </label>
          )}
          {snap.languages.length > 0 && snap.docs.length > 0 && (
            <p className="quiet small">A change applies to PDFs added after it.</p>
          )}
          <input ref={pick} type="file" accept="application/pdf,.pdf" multiple hidden
            onChange={(e) => {
              if (e.target.files) onFiles(Array.from(e.target.files))
              e.target.value = ''
            }} />
        </section>

        <section>
          <h2>Exact text</h2>
          <p className="quiet small">Other spellings are found, too: “SAMPLE, J”, 123 45 6789, XXX-XX-6789.</p>
          <Terms settings={s} set={set} />
        </section>

        <section>
          <h2>
            Types
            <span className="grow" />
            <button className="plain" onClick={() => set({ kinds: [...KINDS.map((k) => k.kind), 'text', 'area'] })}>All</button>
            <button className="plain" onClick={() => set({ kinds: ['text', 'area'] })}>None</button>
          </h2>
          <div className="kinds">
            {KINDS.map((k) => (
              <label key={k.kind} title={k.hint}>
                <input type="checkbox" checked={s.kinds.includes(k.kind)}
                  onChange={(e) => set({
                    kinds: e.target.checked ? [...s.kinds, k.kind] : s.kinds.filter((x) => x !== k.kind),
                  })} />
                {k.name}
              </label>
            ))}
          </div>
        </section>

        <section>
          <h2>Rules in your own words</h2>
          <Rules rules={s.rules} onChange={(rules) => set({ rules })} />
        </section>

        <Ai snap={snap} set={set} />

        <section>
          <h2>Replace with</h2>
          <div className="choices">
            {([
              ['labels', '{PERSON_1}', 'Numbered labels: the same person or number gets the same label in all documents'],
              ['word', '{REDACTED}', 'The same word everywhere'],
              ['stripe', '', 'Black stripe'],
            ] as [Style, string, string][]).map(([v, sample, title]) => (
              <label key={v} title={title} className={s.style === v ? 'on' : ''}>
                <input type="radio" name="style" checked={s.style === v} onChange={() => set({ style: v })} />
                {sample ? <code>{sample}</code> : <span className="stripe" aria-label="Black stripe" />}
              </label>
            ))}
          </div>
          <label className="check">
            <input type="checkbox" checked={s.picturesOnly} onChange={(e) => set({ picturesOnly: e.target.checked })} />
            Export pages as pictures (strictest; the text can’t be selected)
          </label>
          <label className="check">
            <input type="checkbox" checked={snap.remember}
              onChange={(e) => {
                // Read now: by the time `act` sends it, React has set the box back.
                const on = e.target.checked
                return act(() => call('PUT', '/remember', { on }))
              }} />
            Remember these settings (encrypted, key in {keyStore === 'Keychain' ? 'the Keychain' : keyStore})
          </label>
        </section>
      </div>
      <footer>
        {snap.job ? (
          <Progress job={snap.job} />
        ) : (
          <button className={'big' + (snap.scanCurrent ? '' : ' primary')} disabled={!ready || busy}
            onClick={() => act(() => call('POST', '/scan'))}>
            {snap.scannedOnce ? (snap.scanCurrent ? 'Search again' : 'Search again (something changed)') : 'Search'}
          </button>
        )}
      </footer>
    </aside>
  )
}

export function Progress({ job }: { job: NonNullable<Snapshot['job']> }) {
  return (
    <div className="progress">
      <span>{job.what}…</span>
      <progress max={job.total || 1} value={job.total ? job.done : undefined} />
    </div>
  )
}

function Password({ id, act }: { id: number; act: Props['act'] }) {
  const [p, setP] = useState('')
  return (
    <form className="inline" onSubmit={(e) => {
      e.preventDefault()
      act(() => call('POST', `/docs/${id}/password`, { password: p }))
    }}>
      <input type="password" placeholder="Password" value={p} onChange={(e) => setP(e.target.value)} autoComplete="off" />
      <button>Open</button>
    </form>
  )
}

function Terms({ settings, set }: { settings: Settings; set: (p: Partial<Settings>) => void }) {
  const [kind, setKind] = useState('person')
  const [text, setText] = useState('')
  const add = () => {
    const lines = text.split('\n').map((t) => t.trim()).filter(Boolean)
    const fresh = lines.filter((t) => !settings.terms.some((x) => x.text === t && x.kind === kind))
    if (fresh.length) set({ terms: [...settings.terms, ...fresh.map((t) => ({ kind, text: t }))] })
    setText('')
  }
  return (
    <>
      <ul className="terms">
        {settings.terms.map((t, i) => (
          <TermRow key={i} term={t} n={i + 1}
            onChange={(next) => set({
              terms: settings.terms
                .map((x, n) => (n === i ? next : x))
                .filter((x, n) => n === i || x.text !== next.text || x.kind !== next.kind),
            })}
            onRemove={() => set({ terms: settings.terms.filter((_, n) => n !== i) })} />
        ))}
      </ul>
      <form className="inline" onSubmit={(e) => { e.preventDefault(); add() }}>
        <select value={kind} onChange={(e) => setKind(e.target.value)} aria-label="Type of text">
          {TERM_KINDS.map((k) => <option key={k.kind} value={k.kind}>{k.name}</option>)}
        </select>
        <TermInput kind={kind} value={text} onChange={setText} label="Text to redact"
          placeholder={kind === 'person' ? 'First Middle Last' : kind === 'ssn' ? 'Hidden as you type' : 'Text'} />
        <button disabled={!text.trim()}>Add</button>
      </form>
    </>
  )
}

/** One saved entry. Changes apply on Return or on leaving the field; Escape undoes them. */
function TermRow({ term, n, onChange, onRemove }: { term: Term; n: number; onChange: (t: Term) => void; onRemove: () => void }) {
  const [draft, setDraft] = useState<string | null>(null)
  const commit = (value: string) => {
    const text = value.trim()
    setDraft(null)
    // Emptying a field is not a way to remove an entry: × is.
    if (text && text !== term.text) onChange({ ...term, text })
  }
  const digits = (draft ?? term.text).replace(/\D/g, '').length
  return (
    <li>
      <select value={term.kind} aria-label={`Type of entry ${n}`} onChange={(e) => onChange({ ...term, kind: e.target.value })}>
        {!TERM_KINDS.some((k) => k.kind === term.kind) && <option value={term.kind}>{term.kind}</option>}
        {TERM_KINDS.map((k) => <option key={k.kind} value={k.kind}>{k.name}</option>)}
      </select>
      <TermInput kind={term.kind} value={draft ?? term.text} onChange={setDraft} onCommit={commit} original={term.text}
        label={`Entry ${n}`} />
      <button className="x" title="Remove" aria-label={`Remove entry ${n}`} onClick={onRemove}>×</button>
      {/* A hidden typing mistake would leave the real number in. */}
      {term.kind === 'ssn' && digits !== 9 && digits !== 4 && (
        <p className="bad small">An SSN has 9 digits; this has {digits}.</p>
      )}
    </li>
  )
}

/**
 * Social Security numbers show as dots. Not type="password" where avoidable: browsers would offer
 * to save the number with the person's passwords, and those sync.
 */
function TermInput({ kind, value, original, label, placeholder, onChange, onCommit }: {
  kind: string; value: string; original?: string; label: string; placeholder?: string
  onChange: (v: string) => void; onCommit?: (v: string) => void
}) {
  // The saved text counts too, so that an SSN stays hidden while it is being changed.
  const secret = isSecret(kind, value) || (original !== undefined && isSecret(kind, original))
  return (
    <input value={value} aria-label={label} placeholder={placeholder} autoComplete="off" autoCorrect="off" spellCheck={false}
      type={secret && !CAN_HIDE ? 'password' : 'text'} className={secret ? 'secret' : undefined}
      title={secret || !original ? undefined : value}
      onChange={(e) => onChange(e.target.value)}
      onBlur={onCommit && ((e) => onCommit(e.target.value))}
      onKeyDown={onCommit && ((e) => {
        if (e.key === 'Escape') e.currentTarget.value = original ?? ''
        if (e.key === 'Escape' || (e.key === 'Enter' && !e.nativeEvent.isComposing)) e.currentTarget.blur()
      })} />
  )
}

const CAN_HIDE = CSS.supports('-webkit-text-security', 'disc')

function Rules({ rules, onChange }: { rules: string[]; onChange: (r: string[]) => void }) {
  const [text, setText] = useState(rules.join('\n'))
  useEffect(() => setText(rules.join('\n')), [rules])
  return (
    <textarea rows={3} value={text} spellCheck={false}
      placeholder={'One per line, for example:\nall children’s names\nnames of charities'}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => onChange(text.split('\n').map((t) => t.trim()).filter(Boolean))} />
  )
}

function Ai({ snap, set }: { snap: Snapshot; set: (p: Partial<Settings>) => void }) {
  const s = snap.settings
  const [found, setFound] = useState<{ ok: boolean; models: string[]; error?: string } | null>(null)
  const [url, setUrl] = useState(s.aiUrl)
  const needed = s.useAi || s.rules.length > 0
  useEffect(() => {
    if (!needed) return
    let live = true
    getJson<typeof found>('/ai').then((f) => live && setFound(f), () => {})
    return () => { live = false }
  }, [needed, s.aiUrl])
  return (
    <section>
      <h2>Local AI</h2>
      <label className="check">
        <input type="checkbox" checked={s.useAi} onChange={(e) => set({ useAi: e.target.checked })} />
        Also look for names, organizations and addresses with a model on this {computer}
      </label>
      {needed && (
        <>
          <form className="inline" onSubmit={(e) => { e.preventDefault(); set({ aiUrl: url }) }}>
            <input value={url} onChange={(e) => setUrl(e.target.value)} onBlur={() => url !== s.aiUrl && set({ aiUrl: url })}
              aria-label="Local AI address" spellCheck={false} />
          </form>
          {found?.ok ? (
            <select value={s.aiModel ?? ''} onChange={(e) => set({ aiModel: e.target.value || null })} aria-label="Model">
              <option value="">First available model</option>
              {found.models.map((m) => <option key={m}>{m}</option>)}
            </select>
          ) : (
            <p className={found ? 'bad' : 'quiet'}>{found ? found.error : 'Connecting…'}</p>
          )}
          {s.rules.length > 0 && !s.useAi && <p className="quiet small">Used for your rules.</p>}
        </>
      )}
    </section>
  )
}
