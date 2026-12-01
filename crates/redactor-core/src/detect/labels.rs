//! What tax forms say next to the boxes: the value under or beside
//! "Your first name and middle initial" is a name, whatever it is.

use std::sync::LazyLock;

use regex::Regex;

use super::{Finding, Kind, Source, finding};
use crate::geom::Rect;
use crate::text::{NONE, PageText, View, upright};

static AND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+(?:&|and)\s+").unwrap());

/// Joins first and last name boxes side by side into one person.
fn join_names(
    page: &PageText,
    firsts: &[(usize, usize)],
    lasts: &[(usize, usize)],
    out: &mut Vec<Finding>,
) {
    let mut gone = Vec::new();
    for &(vi, f) in firsts {
        let turn = page.views[vi].turn;
        let a = upright(&out[f].rects[0], turn);
        let next = lasts
            .iter()
            .filter(|(v, l)| *v == vi && !gone.contains(l) && *l != f)
            .map(|&(_, l)| (l, upright(&out[l].rects[0], turn)))
            .filter(|(_, b)| b.x0 > a.x1 && (b.cy() - a.cy()).abs() < 0.6 * a.h().max(b.h()))
            .min_by(|x, y| x.1.x0.total_cmp(&y.1.x0));
        if let Some((l, _)) = next {
            let last = out[l].clone();
            let first = &mut out[f];
            first.text = format!("{} {}", first.text, last.text);
            first.key = super::key_of(&first.text);
            first.rects.extend(last.rects);
            gone.push(l);
        }
    }
    gone.sort_unstable();
    for l in gone.into_iter().rev() {
        out.remove(l);
    }
}

struct Label {
    re: Regex,
    kind: Kind,
    /// How many lines below belong to it.
    lines: usize,
}

static LABELS: LazyLock<Vec<Label>> = LazyLock::new(|| {
    use Kind::*;
    let l = |re: &str, kind, lines| Label {
        re: Regex::new(&format!("(?i){re}")).unwrap(),
        kind,
        lines,
    };
    vec![
        l(r"your first name(?: and (?:middle )?initial)?", Person, 1),
        l(r"spouse'?s first name(?: and (?:middle )?initial)?", Person, 1),
        l(r"spouse'?s last name", Person, 1),
        l(r"employee'?s (?:first )?name(?: and initial)?", Person, 1),
        l(r"\blast name\b", Person, 1),
        l(r"name\(?s\)? shown on (?:your )?(?:tax )?(?:return|form 1040)[^\n\t]{0,24}?", Person, 1),
        l(r"name of (?:proprietor|taxpayer|person|debtor|child|student|beneficiary|recipient)[^\n\t]{0,40}", Person, 1),
        l(r"(?:taxpayer|student|borrower|recipient|beneficiary|participant|proprietor)'?s name\b", Person, 1),
        l(r"your name(?:\(s\))?\b", Person, 1),
        l(r"(?:third.party )?designee'?s name", Person, 1),
        l(r"your occupation", Occupation, 1),
        l(r"spouse'?s occupation", Occupation, 1),
        l(r"home address \(number and street\)[^\n\t]*", Address, 1),
        l(r"street address \(including apt[^\n\t]*", Address, 1),
        l(r"\bapt\. no\.", Address, 1),
        l(r"\(1\) (?:first )?name", Person, 4),
        l(r"\(2\) last name", Person, 1),
        l(r"city, town,? or (?:post office|province)[^\n\t]*", Address, 1),
        l(r"employee'?s address and zip code", Address, 3),
        l(r"business address \(including[^\n\t]*", Address, 1),
        l(r"firm'?s address", Address, 1),
        l(r"employer'?s name,? address,? and zip code", Employer, 4),
        l(r"(?:payer|filer|lender|trustee|issuer)'?s(?:/borrower'?s)? name, (?:street )?address[^\n\t]*", Employer, 4),
        l(r"recipient'?s name, (?:street )?address[^\n\t]*", Person, 3),
        l(r"business name\b[^\n\t]{0,30}", Employer, 1),
        l(r"name of (?:payer|employer|bank|financial institution|partnership|corporation|estate or trust)[^\n\t]{0,20}", Employer, 1),
        l(r"(?:print/type )?preparer'?s name", Preparer, 1),
        l(r"firm'?s name(?: \(or yours[^)]*\))?", Preparer, 1),
        l(r"(?:driver'?s license|state id)(?: (?:number|no\.?|#))", Id, 1),
        l(r"(?:routing|account) (?:number|no\.)", Bank, 1),
    ]
});

/// Text that is the form's, not the filer's.
static FORM_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:if|social|medicare|suff|last name|first name|initial|form|instructions|apt\.? no|see|schedule|attach|check|enter|number|address|state|zip code|omb|employer|wages|tax|withheld|income|amount|date|phone|presidential|foreign|line|box|self-employed|occupation|signature|preparer|spouse|total|department|treasury|internal revenue|page|copy|if you|relationship|type|name)\b").unwrap()
});

pub fn find(page: &PageText, wants: &dyn Fn(Kind) -> bool) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut first_names = Vec::new();
    let mut last_names = Vec::new();
    for vi in 0..page.views.len() {
        // The drawing-order view has no lines to look below.
        if vi == 0 && !page.views[0].ocr {
            continue;
        }
        first_names.clear();
        last_names.clear();
        let lines = lines(page, &page.views[vi]);
        for (n, line) in lines.iter().enumerate() {
            let text = &page.views[vi].text[line.start..line.end];
            for label in LABELS.iter().filter(|l| wants(l.kind)) {
                for m in label.re.find_iter(text) {
                    let range = (line.start + m.start(), line.start + m.end());
                    let mut r = None;
                    for w in line.words.iter().filter(|w| w.0 < range.1 && w.1 > range.0) {
                        r = Some(r.map_or(w.2, |a: Rect| a.union(&w.2)));
                    }
                    if let Some(mut r) = r {
                        // "c Employer's name", "If joint return, spouse's
                        // first name": the box starts where its text does.
                        for w in line.words.iter().rev().filter(|w| w.1 <= range.0) {
                            let reach = if w.1 - w.0 <= 3 { 1.5 } else { 0.8 };
                            if r.x0 - w.2.x1 >= reach * r.h() {
                                break;
                            }
                            r.x0 = r.x0.min(w.2.x0);
                        }
                        let r = &r;
                        let before = out.len();
                        values(page, vi, &lines, n, range, r, label, &mut out);
                        let said = text[m.start()..m.end()].to_lowercase();
                        if out.len() == before + 1 && label.kind == Kind::Person {
                            if said.contains("first name") {
                                first_names.push((vi, before));
                            } else if said.contains("last name") {
                                last_names.push((vi, before));
                            }
                        }
                    }
                }
            }
        }
        join_names(page, &first_names, &last_names, &mut out);
    }
    out
}

/// The same for organizations, whose names may have "Tax" in them.
static ORG_FORM_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:social|medicare|suff|instructions|number|address|zip code|omb|withheld|date|phone|self-employed|signature|employer identification|ptin|ein|check if)\b").unwrap()
});

struct Line {
    start: usize,
    end: usize,
    words: Vec<(usize, usize, Rect)>,
    y0: f64,
    y1: f64,
}

fn lines(page: &PageText, v: &View) -> Vec<Line> {
    let mut out = Vec::new();
    let mut start = 0;
    for part in v.text.split_inclusive('\n') {
        let end = start + part.trim_end().len();
        let mut words = Vec::new();
        let mut ws = None;
        let text = &v.text[start..end];
        for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
            match (c.is_whitespace(), ws) {
                (true, Some(s)) => {
                    let r = v.map[start + s..start + i]
                        .iter()
                        .filter(|&&k| k != NONE)
                        .map(|&k| upright(&page.chars[k as usize].rect, v.turn))
                        .reduce(|a, b| a.union(&b));
                    if let Some(r) = r {
                        words.push((start + s, start + i, r));
                    }
                    ws = None;
                }
                (false, None) => ws = Some(i),
                _ => {}
            }
        }
        if let Some(r) = words.iter().map(|w| w.2).reduce(|a, b| a.union(&b)) {
            out.push(Line {
                start,
                end,
                words,
                y0: r.y0,
                y1: r.y1,
            });
        }
        start += part.len();
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn values(
    page: &PageText,
    vi: usize,
    lines: &[Line],
    n: usize,
    label: (usize, usize),
    r: &Rect,
    l: &Label,
    out: &mut Vec<Finding>,
) {
    let v = &page.views[vi];
    // A row of boxes, one per dependent.
    let said = v.text[label.0..label.1].to_lowercase();
    if said.starts_with("(1) first name") || said.starts_with("(2) last name") {
        let before = out.len();
        let mut run: Vec<&(usize, usize, Rect)> = Vec::new();
        let words = lines[n].words.iter().filter(|w| w.0 >= label.1).map(Some);
        for w in words.chain([None]) {
            let ends = match (run.last(), w) {
                (Some(p), Some(w)) => w.2.x0 - p.2.x1 > 2. * p.2.h().max(6.),
                (Some(_), None) => true,
                _ => false,
            };
            if ends {
                push(page, vi, label, (run[0].0, run[run.len() - 1].1), l, out);
                run.clear();
            }
            run.extend(w);
        }
        if out.len() > before {
            return;
        }
    }
    // The box ends where the next label on the line starts.
    let right = lines[n]
        .words
        .iter()
        .filter(|w| w.0 >= label.1 && w.2.x0 > r.x1 + 14.)
        .map(|w| w.2.x0)
        .reduce(f64::min)
        .unwrap_or(r.x1.max(r.x0 + 260.))
        .max(r.x1);
    let mut taken = 0;
    let mut bottom = r.y1;
    for line in lines[n + 1..].iter().take(8) {
        if taken >= l.lines || line.y0 - bottom > 15. || line.y0 > r.y1 + 58. {
            break;
        }
        let words: Vec<_> = line
            .words
            .iter()
            .filter(|w| w.2.x0 >= r.x0 - 6. && w.2.cx() < right - 1.)
            .collect();
        // Stop at a wide gap: another box.
        let mut run: Vec<&(usize, usize, Rect)> = Vec::new();
        for w in words {
            if run
                .last()
                .is_some_and(|p| w.2.x0 - p.2.x1 > 3.2 * p.2.h().max(6.))
            {
                break;
            }
            run.push(w);
        }
        let (Some(first), Some(last)) = (run.first(), run.last()) else {
            continue;
        };
        if first.2.x0 > r.x0 + 90. && l.lines == 1 {
            continue;
        }
        bottom = line.y1;
        if !push(page, vi, label, (first.0, last.1), l, out) {
            if taken > 0 {
                break;
            }
            continue;
        }
        taken += 1;
    }
    if taken > 0 {
        return;
    }
    // Beside the label: "Firm's name  Acme Tax LLC".
    let rest: Vec<_> = lines[n]
        .words
        .iter()
        .filter(|w| w.0 >= label.1 && w.2.x0 - r.x1 < 170.)
        .collect();
    let mut run: Vec<&(usize, usize, Rect)> = Vec::new();
    for w in rest {
        let text = &v.text[w.0..w.1];
        if run.is_empty() && !text.chars().any(char::is_alphanumeric) {
            continue;
        }
        if run
            .last()
            .is_some_and(|p| w.2.x0 - p.2.x1 > 2. * p.2.h().max(6.))
        {
            break;
        }
        run.push(w);
    }
    if let (Some(first), Some(last)) = (run.first(), run.last()) {
        push(page, vi, label, (first.0, last.1), l, out);
    }
}

/// Adds the value if it looks like one.
fn push(
    page: &PageText,
    vi: usize,
    label: (usize, usize),
    range: (usize, usize),
    l: &Label,
    out: &mut Vec<Finding>,
) -> bool {
    let t = page.views[vi].text[range.0..range.1].trim();
    let letters = t.chars().filter(|c| c.is_alphabetic()).count();
    let digits = t.chars().filter(char::is_ascii_digit).count();
    let words = t.split_whitespace().count();
    let is_number = matches!(l.kind, Kind::Bank | Kind::Id);
    let organization = matches!(l.kind, Kind::Employer | Kind::Preparer);
    let ok = if is_number {
        digits >= 4 && words <= 4 && letters <= 4
    } else {
        (letters >= 2 || l.kind == Kind::Address && letters + digits > 0)
            && words <= 9
            && t.len() <= 70
    };
    let printed = if organization {
        &ORG_FORM_WORDS
    } else {
        &FORM_WORDS
    };
    if !ok || printed.is_match(t) && !is_number {
        return false;
    }
    if l.kind == Kind::Person && digits > 0 && (l.lines == 1 || l.lines == 4) {
        return false;
    }
    let kind = if l.kind != Kind::Address && l.lines > 1 && digits > 0 {
        Kind::Address
    } else {
        l.kind
    };
    // Printed headings under an empty box aren't what was filled in.
    let printed = if matches!(kind, Kind::Person | Kind::Occupation) {
        super::words::reads_like_a_form(t)
    } else {
        !is_number && super::words::all_ordinary(t)
    };
    if printed {
        return false;
    }
    // Running text is rarely a name.
    if !is_number && t.starts_with(char::is_lowercase) {
        return false;
    }
    // Set like the label itself: probably the form's own text. A statement
    // may be set in one font throughout, so names aren't ruled out.
    let mut unsure = false;
    let v = &page.views[vi];
    let first = |r: (usize, usize)| {
        v.map[r.0..r.1]
            .iter()
            .find(|i| **i != NONE)
            .map(|i| &page.chars[*i as usize])
    };
    if let (Some(a), Some(b)) = (first(label), first(range))
        && !v.ocr
        && a.font == b.font
        && (a.size - b.size).abs() < 0.05 * a.size
    {
        let named = t.split_whitespace().filter(|w| *w != "&").all(|w| {
            w.starts_with(|c: char| c.is_uppercase())
                || (kind == Kind::Address && w.starts_with(|c: char| c.is_ascii_digit()))
        });
        if !is_number && (!named || words < 2) {
            return false;
        }
        unsure = true;
    }
    let what = match kind {
        Kind::Person => "in a name box",
        Kind::Address => "in an address box",
        Kind::Employer => "in an organization box",
        Kind::Preparer => "in a preparer box",
        Kind::Occupation => "in an occupation box",
        _ => "in a labeled box",
    };
    // "Jordan & Alex Sample" are two people.
    let base = range.0;
    let whole = &page.views[vi].text[range.0..range.1];
    let mut parts = vec![(0, whole.len())];
    if kind == Kind::Person
        && let Some(m) = AND.find(whole)
    {
        parts = vec![(0, m.start()), (m.end(), whole.len())];
    }
    for (s, e) in parts {
        if s < e {
            let r = (base + s, base + e);
            out.push(finding(page, vi, r, kind, Source::Form, unsure, what));
        }
    }
    true
}
