/** Types of information, as shown to people. */
export const KINDS: { kind: string; name: string; hint?: string }[] = [
  { kind: 'person', name: 'Names', hint: 'From name boxes on forms; more with local AI' },
  { kind: 'ssn', name: 'SSN, ITIN' },
  { kind: 'ein', name: 'EIN' },
  { kind: 'ptin', name: 'PTIN' },
  { kind: 'address', name: 'Addresses' },
  { kind: 'birth', name: 'Birth dates' },
  { kind: 'phone', name: 'Phone numbers' },
  { kind: 'email', name: 'Email addresses' },
  { kind: 'bank', name: 'Bank accounts', hint: 'Routing and account numbers, IBAN' },
  { kind: 'card', name: 'Card numbers' },
  { kind: 'id', name: 'License, passport' },
  { kind: 'pin', name: 'Tax PINs' },
  { kind: 'employer', name: 'Employers, payers' },
  { kind: 'preparer', name: 'Tax preparer' },
  { kind: 'occupation', name: 'Occupation' },
  { kind: 'barcode', name: 'Bar codes' },
  { kind: 'signature', name: 'Signatures' },
  { kind: 'picture', name: 'Photos, pictures' },
]

const MORE: Record<string, string> = { text: 'Your text and rules', area: 'Drawn boxes' }

export const kindName = (k: string) => KINDS.find((x) => x.kind === k)?.name ?? MORE[k] ?? k

export const TERM_KINDS = [
  { kind: 'person', name: 'Name' },
  { kind: 'address', name: 'Address' },
  { kind: 'ssn', name: 'SSN' },
  { kind: 'bank', name: 'Account no.' },
  { kind: 'employer', name: 'Organization' },
  { kind: 'text', name: 'Other text' },
]

/** Not to be shown on the screen: SSNs, and what is written like one under another type. */
export const isSecret = (kind: string, text: string) =>
  kind === 'ssn' || /^\s*\d{3}[-–. ]?\d{2}[-–. ]?\d{4}\s*$/.test(text)

const DOTS = '•••-••-••••'

/** A found text as it may be shown: no SSNs, whole or in part of a longer text. (Nine digits found as a bank number are a routing number.) */
export const masked = (kind: string, text: string) =>
  kind === 'ssn' ? DOTS : kind === 'bank' && /^\d{9}$/.test(text) ? text : text.replace(/(?<![\d-])\d{3}[-–. ]?\d{2}[-–. ]?\d{4}(?![\d-])/g, DOTS)
