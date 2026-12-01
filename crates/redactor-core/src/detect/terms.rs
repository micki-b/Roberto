//! Exact text: what the person typed, and the ways it can be written.

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use super::{Finding, Kind, Source, finding, key_of};
use crate::text::{PageText, fold};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Term {
    pub kind: Kind,
    pub text: String,
}

/// A term ready to search for.
pub struct Searcher {
    pub kind: Kind,
    pub key: String,
    patterns: Vec<Pattern>,
    /// For comparing with recognized text, which can be slightly wrong.
    fuzzy: Vec<String>,
    pub source: Source,
}

struct Pattern {
    re: Regex,
    unsure: bool,
    /// Must not be all lower case (names that are also words).
    capital: bool,
    digits: bool,
    why: &'static str,
}

/// Names that are also ordinary words, on their own.
const WORDS: &[&str] = &[
    "april", "art", "august", "baker", "banks", "bell", "bill", "black", "brown", "carpenter",
    "cash", "chance", "church", "cook", "dean", "drew", "farmer", "faith", "field", "fields",
    "ford", "frank", "gene", "grace", "grant", "gray", "green", "hill", "home", "hope", "hunter",
    "jack", "joy", "june", "king", "law", "lee", "long", "mark", "may", "miles", "mills", "nick",
    "page", "park", "parks", "pat", "price", "rich", "rose", "short", "small", "sales", "singer",
    "smith", "state", "stone", "street", "taylor", "wages", "wall", "ward", "west", "white",
    "will", "wood", "woods", "young", "ray", "rob", "sue", "penny", "ruby", "jay", "max", "major",
];

// MARK: - Building

impl Searcher {
    pub fn new(term: &Term, source: Source) -> Option<Searcher> {
        let text = fold(term.text.trim());
        let key = key_of(&text);
        if key.is_empty() {
            return None;
        }
        let mut s = Searcher {
            kind: term.kind,
            key: key.clone(),
            patterns: Vec::new(),
            fuzzy: Vec::new(),
            source,
        };
        let digit_count = text.chars().filter(char::is_ascii_digit).count();
        let letter_count = text.chars().filter(|c| c.is_alphabetic()).count();
        if digit_count >= 4 && letter_count <= 2 {
            s.number(&text);
        } else if term.kind == Kind::Person {
            s.person(&text);
        } else {
            s.phrase(&text, term.kind == Kind::Address);
            // A business may be called like an ordinary word.
            if matches!(term.kind, Kind::Employer | Kind::Preparer) {
                s.capital();
            }
        }
        if key.chars().count() >= 6 {
            s.fuzzy.push(key);
        }
        Some(s)
    }

    /// Just this text as written (names not in lower case: "sample size").
    pub fn exact(text: &str, name: bool) -> Option<Searcher> {
        let text = fold(text.trim());
        let key = key_of(&text);
        if key.is_empty() {
            return None;
        }
        let mut s = Searcher {
            kind: Kind::Text,
            key,
            patterns: Vec::new(),
            fuzzy: Vec::new(),
            source: Source::Term,
        };
        let digits = text.chars().filter(char::is_ascii_digit).count();
        if digits >= 4 && text.chars().filter(|c| c.is_alphabetic()).count() <= 2 {
            s.number(&text);
            s.patterns.truncate(1);
        } else {
            s.add(&phrase_pattern(&text, false), false, "");
            if name {
                s.capital();
            }
        }
        Some(s)
    }

    fn add(&mut self, pattern: &str, unsure: bool, why: &'static str) {
        if let Ok(re) = RegexBuilder::new(pattern).case_insensitive(true).build() {
            self.patterns.push(Pattern {
                re,
                unsure,
                capital: false,
                digits: false,
                why,
            });
        }
    }

    fn capital(&mut self) {
        if let Some(p) = self.patterns.last_mut() {
            p.capital = true;
        }
    }

    /// Any spacing and punctuation between the digits.
    fn number(&mut self, text: &str) {
        let chars: Vec<String> = text
            .chars()
            .filter(|c| c.is_alphanumeric())
            .map(|c| regex::escape(&c.to_string()))
            .collect();
        self.add(&chars.join(r"[\s.\-/]{0,3}"), false, "your text");
        if let Some(p) = self.patterns.last_mut() {
            p.digits = true;
        }
        let d = super::patterns::digits(text);
        if d.len() >= 8 {
            // The usual way of hiding all but the end.
            let last = &d[d.len() - 4..];
            self.add(
                &format!(r"[x*•#][x*•#\s\-]{{2,}}{last}"),
                false,
                "its last four digits",
            );
            if let Some(p) = self.patterns.last_mut() {
                p.digits = true;
            }
        }
    }

    fn phrase(&mut self, text: &str, address: bool) {
        self.add(&phrase_pattern(text, address), false, "your text");
        if address {
            // Lines of an address usually appear on their own, too.
            for part in text.split([',', '\n']).map(str::trim) {
                let has_digit = part.chars().any(|c| c.is_ascii_digit());
                let words = part.split_whitespace().count();
                if part.len() < text.len() && words >= 2 && has_digit {
                    self.add(&phrase_pattern(part, true), false, "part of your text");
                }
            }
        }
    }

    fn person(&mut self, text: &str) {
        // "Last, First Middle" or "First Middle Last"
        let words: Vec<String> = match text.split_once(',') {
            Some((last, rest)) if !is_suffix(rest.trim()) => rest
                .split_whitespace()
                .chain(last.split_whitespace())
                .map(String::from)
                .collect(),
            _ => text
                .split([' ', ','])
                .map(str::trim)
                .filter(|w| !w.is_empty() && !is_suffix(w))
                .map(String::from)
                .collect(),
        };
        let words: Vec<String> = words
            .into_iter()
            .map(|w| w.trim_matches('.').to_string())
            .filter(|w| !w.is_empty())
            .collect();
        const SEP: &str = r"[\s,.]+";
        match words.as_slice() {
            [] => {}
            [one] => {
                let unsure = WORDS.contains(&one.to_lowercase().as_str());
                self.add(&phrase_pattern(one, false), unsure, "your text");
                self.capital();
            }
            [first, middle @ .., last] => {
                let esc = |w: &str| word_pattern(w);
                let initial = |w: &str| {
                    let i: String = w.chars().take(1).collect();
                    format!(r"{}\.?", regex::escape(&i))
                };
                let (f, l) = (esc(first), esc(last));
                // Any one or two middle names or initials, written or not.
                let mid = r"(?:[a-z][a-z'\-]*\.?[\s,]+){0,2}?";
                let given: String = middle
                    .iter()
                    .map(|m| format!(r"(?:(?:{}|{})[\s,.]+)?", esc(m), initial(m)))
                    .collect();
                self.add(&format!(r"{f}{SEP}{given}{l}"), false, "your text");
                let own = if middle.is_empty() {
                    r"[a-z]\.?".to_string()
                } else {
                    middle
                        .iter()
                        .map(|m| format!("{}|{}", esc(m), initial(m)))
                        .collect::<Vec<_>>()
                        .join("|")
                };
                self.add(
                    &format!(r"{l}{SEP}{f}(?:{SEP}(?:{own}))?"),
                    false,
                    "last name first",
                );
                self.add(&format!(r"{f}{SEP}{mid}{l}"), false, "with a middle name");
                self.add(&format!(r"{}\s*{l}", initial(first)), false, "initial and last name");
                self.add(&format!(r"{l},?\s*{}", initial(first)), true, "last name and initial");
                // "Jordan Q & Alex R Sample"
                if !middle.is_empty() {
                    let all: String = middle
                        .iter()
                        .map(|m| format!(r"{SEP}(?:{}|{})", esc(m), initial(m)))
                        .collect();
                    self.add(&format!("{f}{all}"), false, "first and middle name");
                }
                for p in &mut self.patterns {
                    p.capital = true;
                }
                for w in [first, last].into_iter().chain(middle) {
                    if w.chars().count() < 2 || super::words::is_plain(w) {
                        continue;
                    }
                    let lower = w.to_lowercase();
                    let unsure = WORDS.contains(&lower.as_str()) || w.chars().count() < 3;
                    self.add(&esc(w), unsure, "part of the name");
                    self.capital();
                }
            }
        }
    }
}

/// An address the same way however it is abbreviated.
pub fn address_key(text: &str) -> String {
    fold(text)
        .split_whitespace()
        .map(|w| {
            let k = key_of(w);
            SHORT
                .iter()
                .find(|(l, _)| *l == k)
                .map_or(k, |(_, s)| s.to_string())
        })
        .collect()
}

fn is_suffix(w: &str) -> bool {
    matches!(
        w.trim_matches('.').to_lowercase().as_str(),
        "jr" | "sr" | "ii" | "iii" | "iv" | "md" | "phd" | "esq" | "cpa"
    )
}

/// A word, with any apostrophe or hyphen optional or spaced.
fn word_pattern(w: &str) -> String {
    w.chars()
        .map(|c| match c {
            '\'' => "'?".to_string(),
            '-' => r"[\s\-]?".to_string(),
            c => regex::escape(&c.to_string()),
        })
        .collect()
}

const SHORT: &[(&str, &str)] = &[
    ("street", "st"),
    ("avenue", "ave"),
    ("road", "rd"),
    ("drive", "dr"),
    ("lane", "ln"),
    ("boulevard", "blvd"),
    ("court", "ct"),
    ("circle", "cir"),
    ("place", "pl"),
    ("terrace", "ter"),
    ("parkway", "pkwy"),
    ("highway", "hwy"),
    ("apartment", "apt"),
    ("suite", "ste"),
    ("north", "n"),
    ("south", "s"),
    ("east", "e"),
    ("west", "w"),
];

fn phrase_pattern(text: &str, address: bool) -> String {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            let bare = w.trim_matches([',', '.']).to_lowercase();
            if address
                && let Some((long, short)) =
                    SHORT.iter().find(|(l, s)| *l == bare || *s == bare)
            {
                return format!(r"(?:{long}|{short})\.?,?");
            }
            if address {
                format!("{}[.,]?", word_pattern(w.trim_matches([',', '.'])))
            } else {
                word_pattern(w)
            }
        })
        .collect();
    words.join(r"\s+")
}

// MARK: - Searching

impl Searcher {
    pub fn find(&self, page: &PageText, out: &mut Vec<Finding>) {
        for (vi, v) in page.views.iter().enumerate() {
            for p in &self.patterns {
                let mut at = 0;
                while let Some(m) = p.re.find_at(&v.text, at) {
                    let (s, e) = (m.start(), m.end());
                    at = s + v.text[s..].chars().next().map_or(1, char::len_utf8);
                    if at > v.text.len() || s == e {
                        break;
                    }
                    if !whole(&v.text, s, e, p.digits) {
                        continue;
                    }
                    if p.capital && !v.text[s..e].starts_with(char::is_uppercase) {
                        continue;
                    }
                    at = e;
                    let mut f = finding(page, vi, (s, e), self.kind, self.source, p.unsure, p.why);
                    f.key = self.key.clone();
                    out.push(f);
                }
            }
            if v.ocr {
                self.find_fuzzy(page, vi, out);
            }
        }
    }

    /// One letter off, in recognized text.
    fn find_fuzzy(&self, page: &PageText, vi: usize, out: &mut Vec<Finding>) {
        let v = &page.views[vi];
        let mut words: Vec<(usize, usize, String)> = Vec::new();
        let mut start = None;
        for (i, c) in v.text.char_indices().chain([(v.text.len(), ' ')]) {
            match (c.is_whitespace(), start) {
                (true, Some(s)) => {
                    words.push((s, i, key_of(&v.text[s..i])));
                    start = None;
                }
                (false, None) => start = Some(i),
                _ => {}
            }
        }
        for want in &self.fuzzy {
            let n = want.chars().count();
            for i in 0..words.len() {
                let mut joined = String::new();
                for w in words.iter().skip(i).take(6) {
                    joined.push_str(&w.2);
                    let len = joined.chars().count();
                    if len > n + 1 {
                        break;
                    }
                    if len + 1 >= n && joined != *want && within_one(&joined, want) {
                        let mut f = finding(
                            page,
                            vi,
                            (words[i].0, w.1),
                            self.kind,
                            self.source,
                            true,
                            "nearly your text (scan)",
                        );
                        f.key = self.key.clone();
                        out.push(f);
                    }
                }
            }
        }
    }
}

/// Not in the middle of a longer word or number.
fn whole(t: &str, s: usize, e: usize, digits: bool) -> bool {
    let before = t[..s].chars().next_back();
    let after = t[e..].chars().next();
    let test = |c: Option<char>, inner: Option<char>| {
        c.is_some_and(|c| {
            if digits {
                c.is_ascii_digit()
            } else {
                c.is_alphanumeric() && inner.is_some_and(char::is_alphanumeric)
            }
        })
    };
    !test(before, t[s..e].chars().next()) && !test(after, t[s..e].chars().next_back())
}

/// At most one insertion, deletion or substitution apart.
fn within_one(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (a, b) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if b.len() - a.len() > 1 {
        return false;
    }
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    start + end + 1 >= b.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::View;

    fn hits(kind: Kind, term: &str, text: &str) -> Vec<(String, bool)> {
        let t = fold(text);
        let page = PageText {
            chars: Vec::new(),
            views: vec![View {
                map: vec![crate::text::NONE; t.len()],
                text: t,
                ocr: false,
                turn: 0,
            }],
        };
        let mut out = Vec::new();
        Searcher::new(
            &Term {
                kind,
                text: term.into(),
            },
            Source::Term,
        )
        .unwrap()
        .find(&page, &mut out);
        out.into_iter().map(|f| (f.text, f.unsure)).collect()
    }

    fn sure(kind: Kind, term: &str, text: &str, want: &str) {
        let h = hits(kind, term, text);
        assert!(h.contains(&(want.into(), false)), "{term} in {text}: {h:?}");
    }

    #[test]
    fn names() {
        for t in [
            "Jordan Q. Sample",
            "JORDAN SAMPLE",
            "Sample, Jordan Q",
            "SAMPLE JORDAN",
            "J Sample",
            "Jordan Quincy Sample",
            "J. Sample",
        ] {
            sure(Kind::Person, "Jordan Q Sample", t, t);
        }
        // Split over two boxes.
        sure(Kind::Person, "Jordan Sample", "JORDAN\tSAMPLE", "JORDAN SAMPLE");
        sure(Kind::Person, "Jordan Sample", "Dear Jordan:", "Jordan");
        assert!(hits(Kind::Person, "Jordan Sample", "a sample of samples").is_empty());
        assert_eq!(
            hits(Kind::Person, "Mark Testy", "Mark the box"),
            [("Mark".to_string(), true)]
        );
        sure(Kind::Person, "Zoë Müller", "ZOE MULLER", "ZOE MULLER");
    }

    #[test]
    fn numbers() {
        for t in ["123-45-6789", "123 45 6789", "123456789", "XXX-XX-6789"] {
            sure(Kind::Ssn, "123-45-6789", t, t);
        }
        sure(Kind::Ssn, "123-45-6789", "1 2 3 4 5 6 7 8 9", "123456789");
        assert!(hits(Kind::Ssn, "123-45-6789", "51234567890").is_empty());
    }

    #[test]
    fn addresses() {
        let a = "1234 North Elm Street, Apt 5B, Springfield, IL 62704";
        sure(Kind::Address, a, "1234 N. Elm St", "1234 N. Elm St");
        sure(Kind::Address, a, "at IL 62704", "IL 62704");
    }

    #[test]
    fn near_misses() {
        assert!(within_one("jordansarnple".replace("rn", "m").as_str(), "jordansample"));
        assert!(within_one("12345678", "123456789"));
        assert!(!within_one("12345", "123456789"));
    }
}
