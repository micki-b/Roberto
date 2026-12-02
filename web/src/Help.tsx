import { useEffect, useRef, type ReactNode } from 'react'
import { computer, inApp, keyStore, onWindows, shortcut } from './api'

/** Also in crates/roberto-app/src/support.rs: the one address the app opens. */
const SUPPORT = 'https://rupertlibrarian.com/roberto/support/'
const CLICK = onWindows ? 'Ctrl+click' : '⌘-click'

const SECTIONS: { id: string; title: string; body: ReactNode }[] = [
  {
    id: 'start', title: 'Getting started', body: (
      <>
        <p>Roberto removes private information from PDFs, so that you can share, print or upload them. The text itself is removed, not covered up. Your originals are never changed.</p>
        <ol>
          <li><b>Add PDFs</b>, typed or scanned: drop them on the window, or use <b>Add PDFs…</b></li>
          <li><b>Choose what goes</b> on the left: your own text, types of information, and rules.</li>
          <li><b>Search</b>, then review what was found, on the pages and in the list on the right.</li>
          <li><b>Redact.</b> Roberto opens the result again and checks it. A file that fails can’t be saved.</li>
          <li><b>Look through the result</b> before you share it, also under <b>Text a model sees</b>.</li>
        </ol>
      </>
    ),
  },
  {
    id: 'what', title: 'What to redact', body: (
      <>
        <p><b>Exact text</b> is always searched for. Names are found in their other spellings, too, such as “SAMPLE, J”, and numbers with other separators or partly hidden. Change an entry in place; Return applies it, Escape undoes it. Social Security numbers show as dots; in the list, hold <b>Show</b> to see one.</p>
        <p><b>Types</b> are found by how they are written and by the boxes of forms. What is found once is searched for in all open documents. A name that is in no labeled box is found only if you type it or use the local AI.</p>
        <p><b>Rules in your own words</b>, such as “all children’s names”, need a local AI.</p>
        <p><b>Replace with</b> numbered labels, one word, or a black stripe. With labels, the same person or number gets the same label in all open documents.</p>
        <p><b>Export pages as pictures</b> is the strictest: the result has no selectable text.</p>
      </>
    ),
  },
  {
    id: 'review', title: 'Reviewing', body: (
      <>
        <p><b>To decide</b> lists what Roberto isn’t sure about (amber). Nothing can be redacted until each is set to <b>Redact</b> or <b>Keep</b>. Short text found elsewhere, too, such as a name of four letters, is there because it can be something else.</p>
        <p><b>On the page</b>, click a match to redact or keep it. The list shows what you clicked. Draw a box over anything that was missed; click a box you drew to remove it.</p>
        <p><b>In the list</b>, a click goes to the place. Text found in several places opens, so that you can decide each.</p>
        <p><b>Several at once:</b> select rows with the checkboxes, {CLICK} or Shift-click, or a whole type with its heading. Redact and Keep above the list change everything selected; <b>Undo</b> takes it back. Keep asks first if numbers such as SSNs are among them.</p>
        <p><b>If a result fails the check</b>, the message says what is still on which page. Add that text under <b>Exact text</b> and search again, draw a box over it, or choose Keep if it may stay; then redact again.</p>
      </>
    ),
  },
  {
    id: 'ai', title: 'Local AI', body: (
      <>
        <p>Optional: a model on this {computer} also looks for names, organizations and addresses. Rules in your own words need it. It runs in LM Studio or Ollama, which are separate apps.</p>
        <ul>
          <li><b>LM Studio:</b> load a model and start the server in its Developer tab. The address is usually <span className="pick">http://127.0.0.1:1234</span>. Its “lms” tool isn’t needed.</li>
          <li><b>Ollama:</b> start it, with a model downloaded. The address is usually <span className="pick">http://127.0.0.1:11434</span>.</li>
        </ul>
        <p>Then turn on the local AI on the left, check the address, and choose a model.</p>
        <p>The text of your pages is sent to that server, nowhere else. A search fails as a whole if the model doesn’t get to every page.</p>
        <p>Roberto accepts only a server on this {computer}, and only models that the server says run here. It checks before every request, because both programs can also pass requests on to other computers (LM Link, cloud models). If a model isn’t listed, load it on this {computer}. If Roberto can’t tell where models run, it doesn’t use them; an update of LM Studio or Roberto may help.</p>
      </>
    ),
  },
  {
    id: 'limits', title: 'Limits', body: (
      <ul>
        <li>Roberto removes what was found and accepted. <b>No search is perfect: read the result.</b></li>
        <li>Dollar amounts stay. Someone who has the original, or the same figures, could recognize the document.</li>
        <li>Where text follows a replacement on the same line, its position can hint at how long the original was.</li>
        <li>Fonts keep the letters that the document uses somewhere, though not what they spelled.</li>
        <li>Signatures on scans are only guessed at; draw a box if one is missed.</li>
        {onWindows && <li>Handwriting on scans isn’t read: draw a box over handwritten names and numbers.</li>}
        <li>A page Roberto can’t follow with certainty has to be exported as a picture.</li>
      </ul>
    ),
  },
  {
    id: 'privacy', title: 'Privacy', body: (
      <>
        <p>Everything happens on this {computer}. Roberto never connects to the internet, not even for updates. Open documents are in memory only, and so are your decisions: they are gone when you {onWindows ? 'close Roberto' : 'quit'}.</p>
        <p><b>Remember these settings</b> (off by default) keeps your text and choices encrypted on this {computer}, with the key in {onWindows ? keyStore : 'your Keychain'}. Turn it off to delete them.</p>
      </>
    ),
  },
  {
    id: 'keys', title: 'Keyboard and mouse', body: (
      <table>
        <tbody>
          {([
            ['Page', 'Click', 'Redact or keep'],
            ['', 'Shift-click', 'Keep'],
            ['', onWindows ? 'Ctrl+Shift+drag' : 'Control-Shift-drag', 'Draw a box'],
            ['', 'Esc', 'Give up on a box being drawn'],
            ['List', CLICK, 'Select one more'],
            ['', 'Shift-click', 'Select up to here'],
            ['', shortcut('A'), 'Select all in this tab'],
            ['', 'Esc', 'Select none'],
            ['Columns', 'Drag the line between them', 'Change the width'],
            ['Zoom', `${shortcut('+')} or ${shortcut('=')}`, 'Larger'],
            ['', shortcut('−'), 'Smaller'],
            ['', 'Double-click the percentage', 'Fit the width'],
            ['Help', onWindows ? 'F1' : '⌘?', 'This window'],
          ] as const).map(([where, key, what]) => (
            <tr key={where + key}><th>{where}</th><td><kbd>{key}</kbd></td><td>{what}</td></tr>
          ))}
        </tbody>
      </table>
    ),
  },
]

export function Help({ version, onClose }: { version: string; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const d = box.current
    if (d && !d.open) d.showModal()
  }, [])
  // Not links with #…: the window's address stays as it is.
  const go = (id: string) => box.current?.querySelector(`#help-${id}`)?.scrollIntoView({ block: 'start' })
  return (
    <dialog ref={box} className="help" aria-label="Roberto Help" onClose={onClose}
      onClick={(e) => e.target === e.currentTarget && box.current?.close()}>
      <div className="help-in">
        <nav>
          <img src="/roberto-owl.png" alt="" width={72} height={74} />
          {[...SECTIONS, { id: 'about', title: 'About Roberto' }].map((s) => (
            <button key={s.id} className="plain" onClick={() => go(s.id)}>{s.title}</button>
          ))}
        </nav>
        {/* So that the arrow keys scroll. */}
        <article tabIndex={0} autoFocus>
          <button className="x" aria-label="Close" title="Close (Esc)" onClick={() => box.current?.close()}>×</button>
          {SECTIONS.map((s) => (
            <section key={s.id} id={`help-${s.id}`}><h2>{s.title}</h2>{s.body}</section>
          ))}
          <section id="help-about">
            <h2>About Roberto</h2>
            <p>Roberto {version}. Free and open source, MIT License, © 2026 Micki Braun. Source, releases and issues: <span className="pick">github.com/micki-b/Roberto</span></p>
            {/* In the app, the window doesn't leave this page: the app hands the address to the browser. */}
            <p><a href={SUPPORT} {...(inApp ? {} : { target: '_blank', rel: 'noreferrer' })}>Roberto Support</a> (opens in your browser)</p>
            <p>Please don’t put private information or real documents in an issue: issues are public.</p>
            <p>The licenses of included components are {onWindows ? 'in Roberto’s folder' : 'in the app (Show Package Contents ▸ Contents ▸ Resources)'} and on GitHub: THIRD_PARTY_NOTICES.md.</p>
          </section>
        </article>
      </div>
    </dialog>
  )
}
