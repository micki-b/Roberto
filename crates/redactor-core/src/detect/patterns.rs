//! Things recognizable by how they are written: numbers with a known form or
//! check digit, phone numbers, addresses.

use std::sync::LazyLock;

use regex::Regex;

use super::{Finding, Kind, Source, finding};
use crate::text::PageText;

// MARK: - Patterns

macro_rules! re {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).unwrap());
    };
}

re!(SSN, r"\d{3}[ \t.\-]{0,3}\d{2}[ \t.\-]{0,3}\d{4}");
re!(SSNS, r"\b(?:\d{9}){2,4}\b");
re!(SSN_MASKED, r"(?i)[x*•#]{3}[ \-]{0,3}[x*•#]{2}[ \-]{0,3}\d{4}");
re!(MASKED, r"(?i)[x*•#]{4,}[ \-]{0,2}\d{3,4}");
re!(EIN, r"\d{2} ?- ?\d{7}");
re!(PTIN, r"P ?\d{8}");
re!(PHONE, r"(?:\+?1[ .\-]?)?(?:\(\d{3}\)[ ]{0,2}|\d{3}[ .\-])\d{3}[ .\-]\d{4}");
re!(EMAIL, r"(?i)[a-z0-9._%+\-]+ ?@ ?[a-z0-9\-]+(?:\.[a-z0-9\-]+)*\.[a-z]{2,}");
re!(DATE, r"(?i)\d{1,2}[ ]?[/.\-][ ]?\d{1,2}[ ]?[/.\-][ ]?\d{2,4}|\d{4}-\d{2}-\d{2}|(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.? \d{1,2},? \d{4}|\b\d{8}\b");
re!(IBAN, r"\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]{4}){2,7}(?: ?[A-Z0-9]{1,4})?\b");
re!(DIGITS, r"\d(?:[ \-]?\d){3,18}");
re!(CODE, r"\b[A-Z0-9][A-Z0-9\-]{4,18}\b");
re!(POBOX, r"(?i)\bp\.? ?o\.? ?box \d+[a-z]?\b");
re!(STREET, r"(?i)\b\d{1,6}[a-z]?(?:-\d+)? (?:(?:n|s|e|w|ne|nw|se|sw|north|south|east|west)\.? )?(?:[a-z0-9][a-z0-9'.]* ){1,4}?(?:st|street|ave|avenue|rd|road|dr|drive|ln|lane|blvd|boulevard|ct|court|cir|circle|way|pl|place|ter|terrace|pkwy|parkway|hwy|highway|trl|trail|sq|square|loop|row|run|path|pike|aly|alley|cv|cove|xing|crossing|plz|plaza|pt|point)\b\.?(?: (?:n|s|e|w|ne|nw|se|sw)\b\.?)?(?:,? ?(?:(?:apt|unit|ste|suite|fl|floor|rm|room|bldg)\b\.? ?|# ?)[a-z0-9\-]+)?");
re!(CITY, r"\b[A-Z][A-Za-z.'\-]*(?: [A-Z][A-Za-z.'\-]*){0,3},?[ \t]+(?:A[KLRZ]|C[AOT]|D[CE]|FL|GA|HI|I[ADLN]|K[SY]|LA|M[ADEINOST]|N[CDEHJMVY]|O[HKR]|PA|PR|RI|S[CD]|T[NX]|UT|V[AIT]|W[AIVY])[ \t]+\d{5}(?: ?- ?\d{4})?");

// MARK: - Finding

pub fn find(page: &PageText, wants: &dyn Fn(Kind) -> bool) -> Vec<Finding> {
    let mut out = Vec::new();
    for vi in 0..page.views.len() {
        find_in(page, vi, wants, &mut out);
    }
    out
}

fn find_in(page: &PageText, vi: usize, wants: &dyn Fn(Kind) -> bool, out: &mut Vec<Finding>) {
    let v = &page.views[vi];
    let t = v.text.as_str();
    let mut add = |range: (usize, usize), kind: Kind, unsure: bool, why: &str| {
        if wants(kind) {
            out.push(finding(page, vi, range, kind, Source::Pattern, unsure, why));
        }
    };
    let near_by = |s: usize, e: usize, reach: f64| {
        let turn = v.map[s..e]
            .iter()
            .find(|i| **i != crate::text::NONE)
            .map_or(0, |i| page.chars[*i as usize].turn);
        page.rects(v, s, e)
            .first()
            .map(|r| page.around(r, turn, reach))
            .unwrap_or_default()
    };
    let near = |s: usize, e: usize| near_by(s, e, 170.);

    for m in matches(&SSN_MASKED, t) {
        add(m, Kind::Ssn, false, "partly hidden SSN");
    }
    // Boxes side by side, read as one number: a row of dependents' SSNs.
    for m in SSNS.find_iter(t) {
        if has(&near_by(m.start(), m.end(), 600.), &["ssn", "social security"]) {
            for s in (m.start()..m.end()).step_by(9) {
                add((s, s + 9), Kind::Ssn, false, "in a row labeled SSN");
            }
        }
    }
    for (s, e) in matches(&SSN, t) {
        let raw = &t[s..e];
        let d = digits(raw);
        let dashed = raw.matches(['-', '.']).count() >= 2;
        let spaced = raw.contains([' ', '\t']);
        let ctx = near(s, e);
        let labeled = has(&ctx, &["social security", "ssn", "taxpayer id", "itin", "identifying number", "identification number", " tin"]);
        let ein = has(&ctx, &["employer identification", "employer's fed", "federal id", "(ein)", " ein", "firm's ein", "payer's"]);
        let routing = has(&ctx, &["routing", "rtn", "aba "]);
        if raw.contains('\t') && !labeled {
            // A row of boxes labeled at its start: the dependents' SSNs.
            let row = near_by(s, e, 600.);
            if has(&row, &["ssn", "social security"]) && plausible_ssn(&d) && raw.split('\t').count() == 3 {
                add((s, e), Kind::Ssn, false, "in a row labeled SSN");
            }
            continue;
        }
        if dashed && plausible_ssn(&d) {
            add((s, e), Kind::Ssn, false, "written like an SSN");
        } else if routing && aba(&d) {
            add((s, e), Kind::Bank, false, "routing number");
        } else if ein && !labeled {
            add((s, e), Kind::Ein, false, "labeled as an EIN");
        } else if labeled && plausible_ssn(&d) {
            add((s, e), Kind::Ssn, false, "labeled as an SSN");
        } else if spaced && plausible_ssn(&d) && raw.split([' ', '\t']).count() == 3 {
            add((s, e), Kind::Ssn, false, "written like an SSN");
        } else if !spaced && plausible_ssn(&d) {
            add((s, e), Kind::Ssn, true, "nine digits: may be an SSN");
        }
    }
    for m in matches(&EIN, t) {
        add(m, Kind::Ein, false, "written like an EIN");
    }
    for (s, e) in matches(&PTIN, t) {
        add((s, e), Kind::Ptin, false, "written like a PTIN");
    }
    for m in matches(&PHONE, t) {
        add(m, Kind::Phone, false, "written like a phone number");
    }
    for m in matches(&EMAIL, t) {
        add(m, Kind::Email, false, "email address");
    }
    for (s, e) in matches(&DATE, t) {
        let ctx = near(s, e);
        if has(&ctx, &["birth", "dob", "born"]) && !has(&ctx, &["born before", "born after"]) {
            add((s, e), Kind::Birth, false, "labeled as a date of birth");
        }
    }
    for (s, e) in matches(&IBAN, t) {
        if iban(&t[s..e]) {
            add((s, e), Kind::Bank, false, "IBAN");
        }
    }
    for (s, e) in matches(&DIGITS, t) {
        let d = digits(&t[s..e]);
        let grouped = t[s..e].contains([' ', '-']);
        if (13..=19).contains(&d.len()) && b"3456".contains(&d.as_bytes()[0]) && luhn(&d) {
            add((s, e), Kind::Card, false, "valid card number");
            continue;
        }
        if !(4..=17).contains(&d.len()) {
            continue;
        }
        let ctx = near(s, e);
        if (5..=6).contains(&d.len())
            && !grouped
            && has(&ctx, &["protection pin", "ip pin", "select pin", "e-file pin", "efile pin", "enter your pin", "ero pin", "pin as my signature", "efin/pin"])
        {
            add((s, e), Kind::Pin, false, "labeled as a PIN");
        } else if d.len() >= 5 && has(&ctx, &["account number", "account no", "acct", "account #"]) {
            add((s, e), Kind::Bank, d.len() < 6, "labeled as an account number");
        } else if d.len() == 9 && has(&ctx, &["routing"]) && aba(&d) {
            add((s, e), Kind::Bank, false, "routing number");
        }
    }
    for (s, e) in matches(&MASKED, t) {
        add((s, e), Kind::Bank, false, "partly hidden account number");
    }
    for (s, e) in matches(&CODE, t) {
        let w = &t[s..e];
        if !w.bytes().any(|b| b.is_ascii_digit()) {
            continue;
        }
        let ctx = near(s, e);
        if has(&ctx, &["driver's license", "drivers license", "driver license", "state id", "passport"]) {
            add((s, e), Kind::Id, true, "near “license” or “passport”");
        } else if w.len() > 8 && has(&ctx, &["account number", "account no"]) {
            add((s, e), Kind::Bank, false, "labeled as an account number");
        }
    }
    for m in matches(&POBOX, t) {
        add(m, Kind::Address, false, "PO box");
    }
    for m in matches(&STREET, t) {
        // "43 When did you place…" isn't a street.
        let names = t[m.0..m.1]
            .split(|c: char| c == ' ' || c == ',')
            .all(|w| !w.starts_with(|c: char| c.is_lowercase()));
        if !names {
            continue;
        }
        add(m, Kind::Address, false, "written like a street address");
    }
    for m in matches(&CITY, t) {
        add(m, Kind::Address, false, "city, state and ZIP code");
    }
}

/// Matches that don't continue as a longer number or word.
fn matches(re: &Regex, t: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(m) = re.find_at(t, at) {
        let (s, e) = (m.start(), m.end());
        let b = t.as_bytes();
        let glued = |outer: Option<&u8>, inner: u8| {
            outer.is_some_and(|o| {
                (o.is_ascii_digit() && inner.is_ascii_digit())
                    || (o.is_ascii_alphabetic() && inner.is_ascii_alphanumeric())
                    || (o.is_ascii_digit() && inner.is_ascii_alphabetic())
            })
        };
        let first = b[s];
        let last = b[e - 1];
        // Amounts: 1,234,567.89 or 123456789.00
        let amount = last.is_ascii_digit()
            && b.get(e).is_some_and(|c| *c == b',' || *c == b'.')
            && b.get(e + 1).is_some_and(u8::is_ascii_digit)
            || first.is_ascii_digit()
                && s > 1
                && (b[s - 1] == b',' || b[s - 1] == b'.')
                && b[s - 2].is_ascii_digit()
            || s > 0 && b[s - 1] == b'$';
        let bad = glued(s.checked_sub(1).and_then(|i| b.get(i)), first)
            || glued(b.get(e), last)
            || amount;
        if bad {
            // Try again one character on.
            at = s + t[s..].chars().next().map_or(1, char::len_utf8);
        } else {
            out.push((s, e));
            at = e.max(s + 1);
        }
        if at > t.len() {
            break;
        }
    }
    out
}

fn has(ctx: &str, any: &[&str]) -> bool {
    any.iter().any(|a| ctx.contains(&a.to_lowercase()))
}

pub fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

// MARK: - Checks

fn plausible_ssn(d: &str) -> bool {
    d.len() == 9 && &d[..3] != "000" && &d[..3] != "666" && &d[3..5] != "00" && &d[5..] != "0000"
}

fn aba(d: &str) -> bool {
    d.len() == 9
        && d.bytes()
            .zip([3, 7, 1].iter().cycle())
            .map(|(b, w)| u32::from(b - b'0') * w)
            .sum::<u32>()
            % 10
            == 0
}

fn luhn(d: &str) -> bool {
    d.bytes()
        .rev()
        .enumerate()
        .map(|(i, b)| {
            let n = u32::from(b - b'0') * if i % 2 == 1 { 2 } else { 1 };
            if n > 9 { n - 9 } else { n }
        })
        .sum::<u32>()
        % 10
        == 0
}

fn iban(s: &str) -> bool {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !(15..=34).contains(&s.len()) {
        return false;
    }
    let (head, rest) = s.split_at(4);
    let mut m = 0u32;
    for c in rest.chars().chain(head.chars()) {
        let Some(n) = c.to_digit(36) else { return false };
        m = (m * if n > 9 { 100 } else { 10 } + n) % 97;
    }
    m == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Rect, display_matrix};
    use crate::pdfium::RawChar;

    fn page(lines: &[&str]) -> PageText {
        let mut raw = Vec::new();
        for (n, l) in lines.iter().enumerate() {
            for (i, c) in l.chars().enumerate() {
                let (x, y) = (50. + i as f64 * 5., 700. - n as f64 * 14.);
                raw.push(RawChar {
                    ch: c.to_string(),
                    rect: Rect::new(x, y, x + 5., y + 10.),
                    size: 10.,
                    angle: 0.,
                    font: 0,
                });
            }
        }
        let p = Rect::new(0., 0., 612., 792.);
        PageText::new(&raw, &display_matrix(&p, 0), &[], (612., 792.))
    }

    fn found(lines: &[&str]) -> Vec<(Kind, String)> {
        let mut v: Vec<(Kind, String)> = super::super::merge(find(&page(lines), &|_| true))
            .into_iter()
            .map(|f| (f.kind, f.text))
            .collect();
        v.dedup();
        v
    }

    fn is(lines: &[&str], kind: Kind, text: &str) {
        let f = found(lines);
        assert!(f.contains(&(kind, text.into())), "{lines:?} → {f:?}");
    }

    #[test]
    fn finds() {
        is(&["SSN 123-45-6789 x"], Kind::Ssn, "123-45-6789");
        is(&["123 45 6789"], Kind::Ssn, "123 45 6789");
        is(&["XXX-XX-6789"], Kind::Ssn, "XXX-XX-6789");
        is(&["EIN 12-3456789"], Kind::Ein, "12-3456789");
        is(&["call (555) 123-4567 now"], Kind::Phone, "(555) 123-4567");
        is(&["jane.doe@example.com"], Kind::Email, "jane.doe@example.com");
        is(&["Routing number", "021000021"], Kind::Bank, "021000021");
        is(&["Account number", "000123456789"], Kind::Bank, "000123456789");
        is(&["4111 1111 1111 1111"], Kind::Card, "4111 1111 1111 1111");
        is(&["DE89 3704 0044 0532 0130 00"], Kind::Bank, "DE89 3704 0044 0532 0130 00");
        is(&["Date of birth 03/14/1975"], Kind::Birth, "03/14/1975");
        is(&["1234 N Elm Street Apt 5B"], Kind::Address, "1234 N Elm Street Apt 5B");
        is(&["Springfield, IL 62704"], Kind::Address, "Springfield, IL 62704");
        is(&["PTIN P01234567"], Kind::Ptin, "P01234567");
        is(&["Identity Protection PIN", "123456"], Kind::Pin, "123456");
    }

    #[test]
    fn leaves_amounts_alone() {
        assert_eq!(found(&["Wages 123,456,789.00"]), []);
        assert_eq!(found(&["Total 123456789.00"]), []);
        assert_eq!(found(&["$123456789"]), []);
        assert_eq!(found(&["Line 12 2024 94,281"]), []);
    }
}
