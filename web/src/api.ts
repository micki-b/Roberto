export type State = 'accepted' | 'rejected' | 'pending'
export type Style = 'word' | 'labels' | 'stripe'
export interface Rect { x0: number; y0: number; x1: number; y1: number }
export interface Term { kind: string; text: string }
export interface Settings {
  terms: Term[]
  kinds: string[]
  rules: string[]
  style: Style
  useAi: boolean
  aiUrl: string
  aiModel: string | null
  picturesOnly: boolean
  /** Read scanned pages in English and this ('eng': English only; null: the default). */
  scanLanguage: string | null
}
export interface Page { width: number; height: number; problem: string | null; picture: boolean; scanned: boolean }
export interface Doc {
  id: number; name: string; ready: boolean; progress: [number, number]
  error: string | null; needsPassword: boolean; pages: Page[]; cleaned: string[]
}
export interface Match {
  id: number; doc: number; page: number; kind: string; text: string; rects: Rect[]
  source: string; state: State; key: string; why: string; label: string | null
}
export interface Export {
  doc: number; current: boolean; ok: boolean; removed: number; size: number; pages: number
  problems: { page: number; what: string }[]
}
export interface Snapshot {
  docs: Doc[]; settings: Settings; remember: boolean; saved: boolean; matches: Match[]
  job: { what: string; done: number; total: number } | null
  error: string | null; scanCurrent: boolean; scannedOnce: boolean; searchMs: number | null; version: string; edition: string; blocked: string | null
  exports: Export[]
  /** What scanned pages can be read in besides English; empty: no choice (all at once). */
  languages: { id: string; name: string }[]
  defaultLanguage: string | null
}

const token = document.querySelector<HTMLMetaElement>('meta[name=redactor-token]')?.content ?? ''

/** In development the proxy adds the token. */
const auth: Record<string, string> = token.startsWith('__') ? {} : { 'x-redactor-token': token }

async function request(method: string, path: string, body?: BodyInit, type?: string) {
  const headers: Record<string, string> = { ...auth }
  if (type) headers['content-type'] = type
  const r = await fetch('/api' + path, { method, headers, body })
  if (!r.ok) throw new Error((await r.text()) || 'Roberto isn’t running.')
  return r
}

export const call = (method: string, path: string, body?: unknown) =>
  request(method, path, body === undefined ? undefined : JSON.stringify(body), body === undefined ? undefined : 'application/json')

export const getJson = async <T>(path: string): Promise<T> => (await request('GET', path)).json()

/** As bytes: the app's window doesn't pass files on. */
export const upload = async (file: File) =>
  request('POST', '/docs?name=' + encodeURIComponent(file.name), await file.arrayBuffer(), 'application/octet-stream')

export const inApp = document.querySelector<HTMLMetaElement>('meta[name=redactor-app]')?.content === 'yes'

/** The system the engine runs on, which is the one the window is on. In
 * development (no value filled in), the browser's. */
const os = document.querySelector<HTMLMetaElement>('meta[name=redactor-os]')?.content ?? ''
export const onWindows = os.startsWith('__') ? navigator.userAgent.includes('Windows') : os === 'windows'
/** For “on this Mac”. */
export const computer = onWindows ? 'PC' : 'Mac'
/** Where the saved list's key is. */
export const keyStore = onWindows ? 'Credential Manager' : 'Keychain'
/** A shortcut with ⌘, or Ctrl on Windows: shortcut('A'). */
export const shortcut = (k: string) => (onWindows ? 'Ctrl+' : '⌘') + k
/** ⌘ held (Ctrl on Windows), without the other. */
export const command = (e: { metaKey: boolean; ctrlKey: boolean }) => (onWindows ? e.ctrlKey && !e.metaKey : e.metaKey && !e.ctrlKey)

export async function blobUrl(path: string): Promise<string> {
  return URL.createObjectURL(await (await request('GET', path)).blob())
}

/** The app asks where to save; a browser downloads. */
export async function download(path: string, name: string) {
  if (inApp) return void (await call('POST', path.replace(/\/file$/, '') + '/save'))
  const url = await blobUrl(path)
  const a = document.createElement('a')
  a.href = url
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 10_000)
}
