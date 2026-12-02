import { onWindows, type Snapshot } from './api'

const n = (count: number, one: string, many = one + 's') => `${count.toLocaleString()} ${count === 1 ? one : many}`

function took(ms: number) {
  if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 995 ? 2 : ms < 9_950 ? 1 : 0)} s`
  const s = Math.round(ms / 1000)
  return `${Math.floor(s / 60)} min ${s % 60} s`
}

/** What is open, found and removed. Counts only: no document text. */
function stats(snap: Snapshot) {
  if (!snap.docs.length) return []
  const pages = snap.docs.reduce((sum, d) => sum + d.pages.length, 0)
  const out = [n(snap.docs.length, 'document'), n(pages, 'page')]
  if (!snap.scannedOnce && !snap.matches.length) return out
  const count = (s: string) => snap.matches.filter((m) => m.state === s).length
  const pending = count('pending')
  out.push(`${snap.matches.length.toLocaleString()} found`, `${count('accepted').toLocaleString()} to redact`, `${count('rejected').toLocaleString()} to keep`)
  if (pending) out.push(`${pending.toLocaleString()} to decide`)
  const done = snap.exports.filter((e) => e.current && e.ok)
  if (done.length) out.push(`${n(done.reduce((sum, e) => sum + e.removed, 0), 'place')} removed`)
  if (snap.searchMs !== null) out.push(`searched in ${took(snap.searchMs)}`)
  return out
}

export function StatusBar({ snap, onHelp }: { snap: Snapshot; onHelp: () => void }) {
  const text = stats(snap).join(' · ')
  return (
    <footer className="status">
      <span>Roberto {snap.version} · {snap.edition}</span>
      <button className="plain" title={`Help (${onWindows ? 'F1' : '⌘?'})`} aria-label="Help" onClick={onHelp}>
        <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" aria-hidden="true">
          <circle cx="8" cy="8" r="6.6" />
          <path d="M6.1 6.3a1.95 1.95 0 1 1 2.9 1.7c-.7.4-1 .8-1 1.5" />
          <circle cx="8" cy="11.6" r=".4" fill="currentColor" />
        </svg>
      </button>
      <span className="grow" />
      <span className="name" title={text}>{text}</span>
    </footer>
  )
}
