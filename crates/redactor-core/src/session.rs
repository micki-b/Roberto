//! Documents being worked on, what was found in them, and what the person
//! decided. Everything is in memory only.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::detect::{self, Finding, Kind, Source, ai::LocalAi, labels, patterns};
use crate::detect::terms::{Searcher, Term};
use crate::error::Result;
use crate::geom::{Matrix, Rect, display_matrix, display_size};
use crate::normalize::{self, PageInfo};
use crate::ocr::{self, Seen};
use crate::pdfium::{Bitmap, Doc, Pdfium, RawChar};
use crate::text::PageText;

const OCR_SCALE: f64 = ocr::PPI as f64 / 72.;

// MARK: - Documents

pub struct Document {
    pub name: String,
    pub bytes: Vec<u8>,
    pub doc: Doc,
    pub pages: Vec<Page>,
    pub cleaned: Vec<String>,
}

pub struct Page {
    pub info: PageInfo,
    /// Page space → display space.
    pub display: Matrix,
    pub size: (f64, f64),
    pub raw: Vec<RawChar>,
    pub text: PageText,
    pub seen: Seen,
    /// The page was read from its picture.
    pub read: bool,
    /// Handwriting near "signature" on a scan (display space).
    pub ink: Vec<Rect>,
}

impl Page {
    /// Pictures on the page, as shown.
    pub fn images(&self) -> Vec<Rect> {
        let page = Rect::new(0., 0., self.size.0, self.size.1);
        self.info
            .facts
            .images
            .iter()
            .filter_map(|r| self.display.map_rect(r).intersection(&page))
            .collect()
    }

    /// The share of the page covered by pictures (at most 1).
    pub fn scan_share(&self) -> f64 {
        let total: f64 = self.images().iter().map(Rect::area).sum();
        (total / (self.size.0 * self.size.1)).min(1.)
    }
}

impl Document {
    /// Opens and cleans a PDF and reads its pages. `on_page(done, total)`.
    pub fn open(
        name: &str,
        bytes: &[u8],
        password: Option<&str>,
        pdfium: &Pdfium,
        on_page: &mut dyn FnMut(usize, usize),
    ) -> Result<Document> {
        let n = normalize::normalize(bytes, password, pdfium)?;
        let doc = pdfium.open(n.bytes.clone())?;
        let total = n.pages.len();
        let mut pages = Vec::new();
        for (i, info) in n.pages.into_iter().enumerate() {
            on_page(i, total);
            pages.push(read_page(&doc, i, info)?);
        }
        on_page(total, total);
        Ok(Document {
            name: name.into(),
            bytes: n.bytes,
            doc,
            pages,
            cleaned: n.cleaned,
        })
    }
}

/// Reads a page: its text, and its picture where there may be more.
pub fn read_page(doc: &Doc, index: usize, info: PageInfo) -> Result<Page> {
    let display = display_matrix(&info.visible, info.rotate);
    let size = display_size(&info.visible, info.rotate);
    let raw = doc.chars(index)?;
    let letters = raw.iter().filter(|c| !c.ch.trim().is_empty()).count();
    let mut page = Page {
        display,
        size,
        raw,
        text: PageText::default(),
        seen: Seen::default(),
        read: false,
        ink: Vec::new(),
        info,
    };
    // Pictures, or letters drawn as shapes.
    let full = letters < 50
        || page.scan_share() > 0.004
        || page.info.facts.curves > 400
        || page.info.problem.is_some();
    let bitmap = doc.render(index, OCR_SCALE, 4200)?;
    page.seen = ocr::look(&bitmap, full)?;
    page.read = full;
    page.text = PageText::new(&page.raw, &page.display, &page.seen.words, page.size);
    if full && page.scan_share() > 0.4 {
        page.ink = signature_ink(&page, &bitmap);
    }
    Ok(page)
}

/// Handwriting above or beside the word "signature".
fn signature_ink(page: &Page, bmp: &Bitmap) -> Vec<Rect> {
    let (sx, sy) = (
        f64::from(bmp.width) / page.size.0,
        f64::from(bmp.height) / page.size.1,
    );
    let words: Vec<Rect> = page
        .seen
        .words
        .iter()
        .map(|w| {
            Rect::new(
                w.rect.x0 * page.size.0,
                w.rect.y0 * page.size.1,
                w.rect.x1 * page.size.0,
                w.rect.y1 * page.size.1,
            )
        })
        .collect();
    let mut out: Vec<Rect> = Vec::new();
    for (w, r) in page.seen.words.iter().zip(&words) {
        if !w.text.to_lowercase().contains("signature") {
            continue;
        }
        for zone in [
            Rect::new(r.x0 - 16., r.y0 - 62., r.x0 + 260., r.y0 - 1.),
            Rect::new(r.x1 + 4., r.y0 - 16., r.x1 + 230., r.y1 + 8.),
        ] {
            let mut pts = Vec::new();
            let (x0, x1) = (
                (zone.x0 * sx).max(0.) as u32,
                ((zone.x1 * sx) as u32).min(bmp.width),
            );
            let (y0, y1) = (
                (zone.y0 * sy).max(0.) as u32,
                ((zone.y1 * sy) as u32).min(bmp.height),
            );
            for y in y0..y1 {
                let mut row = Vec::new();
                for x in x0..x1 {
                    let i = ((y * bmp.width + x) * 3) as usize;
                    let p = &bmp.pixels[i..i + 3];
                    let dark = p.iter().map(|&v| u32::from(v)).sum::<u32>() < 420;
                    let (px, py) = (f64::from(x) / sx, f64::from(y) / sy);
                    if dark && !words.iter().any(|w| w.grow(1.5, 1.5).contains(px, py)) {
                        row.push((px, py));
                    }
                }
                // The line to sign on isn't handwriting.
                if (row.len() as f64) < 0.5 * f64::from(x1.saturating_sub(x0)) {
                    pts.extend(row);
                }
            }
            let share = pts.len() as f64 / f64::from(((x1 - x0.min(x1)) * (y1 - y0.min(y1))).max(1));
            if (0.004..0.4).contains(&share) {
                let b = Rect::around(pts).grow(3., 3.);
                if b.w() > 30. && !out.iter().any(|o| o.intersects(&b)) {
                    out.push(b);
                }
            }
        }
    }
    out
}

// MARK: - Settings

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// `{REDACTED}`
    Word,
    /// `{PERSON_1}`
    Labels,
    /// A black stripe
    Stripe,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub terms: Vec<Term>,
    pub kinds: BTreeSet<Kind>,
    pub rules: Vec<String>,
    pub style: Style,
    pub use_ai: bool,
    pub ai_url: String,
    pub ai_model: Option<String>,
    /// Export every page as a picture.
    pub pictures_only: bool,
    /// Read scanned pages in English and this language, where the person picks
    /// one ([`crate::ocr::languages`]; "eng": English only). None: the system's.
    #[serde(default)]
    pub scan_language: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            terms: Vec::new(),
            kinds: Kind::ALL
                .into_iter()
                .filter(|k| *k != Kind::Occupation)
                .collect(),
            rules: Vec::new(),
            style: Style::Labels,
            use_ai: false,
            ai_url: "http://127.0.0.1:1234".into(),
            ai_model: None,
            pictures_only: false,
            scan_language: None,
        }
    }
}

// MARK: - Matches

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Accepted,
    Rejected,
    Pending,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub id: u64,
    pub doc: u64,
    pub page: usize,
    pub kind: Kind,
    pub text: String,
    /// Display space.
    pub rects: Vec<Rect>,
    pub source: Source,
    pub state: State,
    pub key: String,
    pub why: String,
}

/// What a scan is still doing: `(document, page)` done of all, and what.
pub type Progress<'a> = &'a mut dyn FnMut(usize, usize, &str);

/// The fewest letters or digits of a finding that is looked for elsewhere.
pub(crate) const SHORTEST: usize = 4;

/// Looks for everything wanted in all documents. Fails as a whole if any
/// part can't be done, so that nothing is skipped silently.
pub fn scan(
    docs: &[(u64, &Document)],
    s: &Settings,
    progress: Progress,
) -> Result<Vec<(u64, usize, Finding)>> {
    let wants = |k: Kind| s.kinds.contains(&k);
    let rules: Vec<String> = s
        .rules
        .iter()
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty())
        .collect();
    let ai = if s.use_ai || !rules.is_empty() {
        Some(LocalAi::new(&s.ai_url, s.ai_model.clone())?)
    } else {
        None
    };
    let total: usize = docs.iter().map(|d| d.1.pages.len()).sum();
    let mut searchers: Vec<Searcher> = s
        .terms
        .iter()
        .filter_map(|t| Searcher::new(t, Source::Term))
        .collect();
    let mut found: HashMap<(u64, usize), Vec<Finding>> = HashMap::new();
    let mut done = 0;
    for (id, d) in docs {
        for (pi, p) in d.pages.iter().enumerate() {
            progress(done, total, "Searching");
            let list = found.entry((*id, pi)).or_default();
            for s in &searchers {
                s.find(&p.text, list);
            }
            list.extend(patterns::find(&p.text, &wants));
            list.extend(labels::find(&p.text, &wants));
            regions(p, &wants, list);
            done += 1;
        }
    }
    if let Some(ai) = &ai {
        ask_all(docs, ai, s, &rules, &mut found, progress)?;
    }

    // What was found in one place is looked for everywhere.
    progress(total, total, "Looking for the same everywhere");
    let mut known: HashSet<String> = searchers.iter().map(|s| s.key.clone()).collect();
    let mut spread: Vec<Searcher> = Vec::new();
    let mut keys: Vec<&(u64, usize)> = found.keys().collect();
    keys.sort();
    for k in keys {
        for f in found[k].iter().filter(|f| !f.unsure && f.kind.spreads()) {
            // As short as the result's check looks for (export.rs): what it would
            // find has to be offered here first.
            let long_enough = f.key.chars().count() >= SHORTEST;
            let masked = f.text.contains(['*', '•']) || f.text.to_lowercase().contains("xxx");
            if f.source != Source::Term
                && long_enough
                && !masked
                && known.insert(f.key.clone())
                && let Some(mut s) = Searcher::new(
                    &Term {
                        kind: f.kind,
                        text: f.text.clone(),
                    },
                    Source::Form,
                )
            {
                s.source = Source::Form;
                spread.push(s);
            }
        }
    }
    searchers.clear();
    for (id, d) in docs {
        for (pi, p) in d.pages.iter().enumerate() {
            let list = found.entry((*id, pi)).or_default();
            let before = list.len();
            for s in &spread {
                s.find(&p.text, list);
            }
            // Words of a name that was only guessed at.
            let mut n = 0;
            list.retain(|f| {
                n += 1;
                n <= before
                    || f.why != "part of the name"
                    || !detect::words::all_ordinary(&f.text)
            });
            for f in &mut list[before..] {
                // Parts of names found by guesswork need a look.
                if f.why == "part of the name"
                    || f.why.contains("initial")
                    // Short ones can be something else.
                    || f.key.chars().count() == SHORTEST
                {
                    f.unsure = true;
                }
                f.why = if f.why == "part of the name" {
                    "part of a name found elsewhere".into()
                } else {
                    "found elsewhere, too".into()
                };
            }
        }
    }

    let mut out = Vec::new();
    for (id, d) in docs {
        for pi in 0..d.pages.len() {
            let list = found.remove(&(*id, pi)).unwrap_or_default();
            out.extend(detect::merge(list).into_iter().map(|f| (*id, pi, f)));
        }
    }
    link(&mut out);
    Ok(out)
}

/// Asks the local AI about every page, a few at a time. All or nothing.
fn ask_all(
    docs: &[(u64, &Document)],
    ai: &LocalAi,
    s: &Settings,
    rules: &[String],
    found: &mut HashMap<(u64, usize), Vec<Finding>>,
    progress: &mut dyn FnMut(usize, usize, &str),
) -> Result<()> {
    let todo: Vec<(u64, usize, &Page)> = docs
        .iter()
        .flat_map(|(id, d)| d.pages.iter().enumerate().map(|(i, p)| (*id, i, p)))
        .collect();
    let total = todo.len();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed = std::sync::atomic::AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::channel();
    use std::sync::atomic::Ordering::Relaxed;
    progress(0, total, "Asking the local AI");
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let (tx, next, failed, todo) = (tx.clone(), &next, &failed, &todo);
            scope.spawn(move || {
                let wants = |k: Kind| s.use_ai && s.kinds.contains(&k);
                while !failed.load(Relaxed)
                    && let Some((id, i, p)) = todo.get(next.fetch_add(1, Relaxed))
                {
                    let r = ai.find(&p.text, &wants, rules);
                    failed.fetch_or(r.is_err(), Relaxed);
                    if tx.send((*id, *i, r)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let mut done = 0;
        let mut error = None;
        for (id, i, r) in rx {
            match r {
                Ok(list) => found.entry((id, i)).or_default().extend(list),
                Err(e) => error = Some(e),
            }
            done += 1;
            progress(done, total, "Asking the local AI");
        }
        match error {
            Some(e) => Err(e),
            // A worker that died would leave pages out.
            None if done < total => Err(crate::error::Error::Other(
                "The local AI didn't get to every page.".into(),
            )),
            None => Ok(()),
        }
    })
}

/// Gives the same person or number one key, so it gets one label.
fn link(all: &mut [(u64, usize, Finding)]) {
    // "XXX-XX-6789" is the SSN that ends in 6789, if there is just one.
    let full: BTreeSet<String> = all
        .iter()
        .filter(|f| f.2.kind == Kind::Ssn && f.2.key.len() == 9)
        .map(|f| f.2.key.clone())
        .collect();
    for (_, _, f) in all.iter_mut() {
        if f.kind == Kind::Ssn && f.key.len() >= 4 && !full.contains(&f.key) {
            let last: String = f.key[f.key.len() - 4..].into();
            let mut same = full.iter().filter(|k| k.ends_with(&last));
            if let (Some(k), None) = (same.next(), same.next()) {
                f.key = k.clone();
            }
        }
    }
    // "JORDAN SAMPLE" and "Jordan Q Sample", "Jordan" and "Sample": a name
    // whose words all belong to exactly one longer name is that person.
    let words = |t: &str| -> BTreeSet<String> {
        t.split(|c: char| !c.is_alphanumeric())
            .map(detect::key_of)
            .filter(|w| !w.is_empty())
            .collect()
    };
    let names: Vec<(String, BTreeSet<String>)> = {
        let mut m: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (_, _, f) in all.iter().filter(|f| f.2.kind == Kind::Person) {
            let w = words(&f.text);
            let e = m.entry(f.key.clone()).or_default();
            if w.len() > e.len() {
                *e = w;
            }
        }
        m.into_iter().collect()
    };
    // What the person typed keeps its own identity.
    let typed: BTreeSet<String> = all
        .iter()
        .filter(|f| f.2.kind == Kind::Person && f.2.source == Source::Term)
        .map(|f| f.2.key.clone())
        .collect();
    let mut alias: HashMap<String, String> = HashMap::new();
    for (k, w) in names.iter().filter(|(k, _)| !typed.contains(k)) {
        let mut bigger: Vec<&(String, BTreeSet<String>)> = names
            .iter()
            .filter(|(k2, w2)| k2 != k && w2.len() > w.len() && w.is_subset(w2))
            .collect();
        bigger.sort_by_key(|b| std::cmp::Reverse(b.1.len()));
        let one = match bigger.as_slice() {
            [one] => Some(one),
            // Several spellings of the same longest name.
            [first, rest @ ..] if rest.iter().all(|r| r.1.is_subset(&first.1)) => Some(first),
            _ => None,
        };
        if let Some(b) = one {
            alias.insert(k.clone(), b.0.clone());
        }
    }
    // A last name that several people share is nobody in particular.
    let full: Vec<(String, BTreeSet<String>)> = names
        .iter()
        .filter(|(_, w)| w.len() > 1)
        .filter(|(_, w)| !names.iter().any(|(_, o)| o.len() > w.len() && w.is_subset(o)))
        .filter(|(_, w)| !["mr", "mrs", "ms", "dr"].iter().any(|t| w.contains(*t)))
        .cloned()
        .collect();
    for (_, _, f) in all.iter_mut().filter(|f| f.2.kind == Kind::Person) {
        let w = words(&f.text);
        if w.len() == 1 && full.iter().filter(|(_, n)| w.is_subset(n)).count() > 1 {
            f.key = detect::key_of(&f.text);
            alias.remove(&f.key);
            continue;
        }
        let mut seen = 0;
        while let Some(a) = alias.get(&f.key) {
            f.key = a.clone();
            seen += 1;
            if seen > 8 {
                break;
            }
        }
    }
}

/// Bar codes, faces, signatures and pictures.
fn regions(p: &Page, wants: &dyn Fn(Kind) -> bool, out: &mut Vec<Finding>) {
    let place = |r: &Rect| {
        Rect::new(
            r.x0 * p.size.0,
            r.y0 * p.size.1,
            r.x1 * p.size.0,
            r.y1 * p.size.1,
        )
    };
    let mut add = |kind: Kind, rect: Rect, unsure: bool, what: &str| {
        if wants(kind) {
            out.push(Finding {
                kind,
                text: what.into(),
                rects: vec![rect],
                source: Source::Image,
                unsure,
                key: kind.label().into(),
                why: String::new(),
            });
        }
    };
    for b in &p.seen.barcodes {
        add(Kind::Barcode, place(b).grow(5., 5.), false, "Bar code");
    }
    for f in &p.seen.faces {
        let r = place(f);
        add(Kind::Picture, r.grow(r.w() * 0.3, r.h() * 0.45), false, "Face");
    }
    for i in &p.ink {
        add(Kind::Signature, *i, true, "Handwriting near “signature”");
    }
    let page = p.size.0 * p.size.1;
    if p.scan_share() < 0.4 {
        for r in p.images() {
            if (0.0004..0.25).contains(&(r.area() / page)) {
                add(Kind::Picture, r, false, "Picture (logo, signature…)");
            }
        }
    }
}

// MARK: - Labels

/// Numbers things in the order they appear: `{PERSON_1}`, `{PERSON_2}`…
pub fn labels(matches: &[Match]) -> HashMap<u64, String> {
    let mut ids: HashMap<(Kind, String), usize> = HashMap::new();
    let mut counts: HashMap<Kind, usize> = HashMap::new();
    let mut out = HashMap::new();
    let mut sorted: Vec<&Match> = matches
        .iter()
        .filter(|m| m.state == State::Accepted)
        .collect();
    sorted.sort_by_key(|m| (m.doc, m.page));
    for m in sorted {
        let label = if m.kind.unnumbered() {
            format!("{{{}}}", m.kind.label())
        } else {
            let n = *ids.entry((m.kind, m.key.clone())).or_insert_with(|| {
                let c = counts.entry(m.kind).or_default();
                *c += 1;
                *c
            });
            format!("{{{}_{n}}}", m.kind.label())
        };
        out.insert(m.id, label);
    }
    out
}
