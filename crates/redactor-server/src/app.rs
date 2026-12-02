//! The state behind the window, and the work done in the background.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use redactor_core::detect::ai::LocalAi;
use redactor_core::detect::{Finding, Kind, Source};
use redactor_core::error::Error;
use redactor_core::export::{Job, Problem, export};
use redactor_core::geom::Rect;
use redactor_core::ocr;
use redactor_core::pdfium::Pdfium;
use redactor_core::session::{Document, Match, Settings, State, labels, scan};
use serde::Serialize;

use crate::vault;

#[derive(Clone)]
pub struct App {
    pub pdfium: Pdfium,
    inner: Arc<Mutex<Inner>>,
}

#[derive(Default)]
pub struct Inner {
    next: u64,
    pub docs: Vec<Entry>,
    pub settings: Settings,
    pub remember: bool,
    pub matches: Vec<Match>,
    /// Goes up with every change that makes the last scan outdated.
    rev: u64,
    scanned: Option<u64>,
    /// How long the last finished search took.
    search_time: Option<std::time::Duration>,
    /// Goes up with every change to matches or options: outdates exports.
    edits: u64,
    pub job: Option<Work>,
    pub error: Option<String>,
    pub exports: HashMap<u64, Exported>,
}

pub struct Entry {
    pub id: u64,
    pub name: String,
    pub doc: Option<Arc<Document>>,
    /// Waiting to be opened (a password may be needed).
    bytes: Option<Arc<Vec<u8>>>,
    pub progress: (usize, usize),
    pub error: Option<String>,
    pub needs_password: bool,
    pub pictures: BTreeSet<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub what: String,
    pub done: usize,
    pub total: usize,
}

pub struct Exported {
    pub edits: u64,
    pub bytes: Arc<Vec<u8>>,
    pub problems: Vec<Problem>,
    pub removed: usize,
    pub text: Vec<String>,
    pub doc: Option<Arc<redactor_core::pdfium::Doc>>,
}

// MARK: - What the window sees

/// Where this copy comes from.
const EDITION: &str = if cfg!(feature = "app-store") {
    "App Store"
} else if cfg!(windows) {
    "Windows"
} else {
    "GitHub"
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    docs: Vec<DocView>,
    settings: Settings,
    remember: bool,
    saved: bool,
    matches: Vec<MatchView>,
    job: Option<Work>,
    error: Option<String>,
    scan_current: bool,
    scanned_once: bool,
    search_ms: Option<u64>,
    version: &'static str,
    edition: &'static str,
    /// Why nothing can be exported yet.
    blocked: Option<String>,
    exports: Vec<ExportView>,
    kinds: Vec<KindView>,
    /// What scanned pages can be read in besides English; empty: no choice.
    languages: Vec<LanguageView>,
    /// The one read unless the person picks ("eng": none).
    default_language: Option<&'static str>,
}

#[derive(Serialize)]
struct LanguageView {
    id: &'static str,
    name: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DocView {
    id: u64,
    name: String,
    ready: bool,
    progress: (usize, usize),
    error: Option<String>,
    needs_password: bool,
    pages: Vec<PageView>,
    cleaned: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PageView {
    width: f64,
    height: f64,
    problem: Option<String>,
    picture: bool,
    /// Read from its picture.
    scanned: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MatchView {
    #[serde(flatten)]
    m: Match,
    label: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportView {
    doc: u64,
    current: bool,
    ok: bool,
    problems: Vec<Problem>,
    removed: usize,
    size: usize,
    pages: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KindView {
    kind: Kind,
    label: &'static str,
}

pub type Outcome<T> = Result<T, String>;

/// The scanned pages' language must be one offered here.
fn language(s: &Settings) -> Outcome<()> {
    match s.scan_language.as_deref() {
        None => Ok(()),
        Some(l) if l == "eng" || ocr::languages().iter().any(|o| o.0 == l) => Ok(()),
        Some(_) => Err("Scanned pages can't be read in that language here.".into()),
    }
}

// MARK: - Actions

impl App {
    pub fn new(pdfium: Pdfium) -> Self {
        let mut inner = Inner::default();
        match vault::load() {
            Ok(Some(s)) => {
                inner.settings = s;
                inner.remember = true;
            }
            Ok(None) => {}
            Err(e) => inner.error = Some(format!("Your saved list wasn't loaded. {e}")),
        }
        if language(&inner.settings).is_err() {
            inner.settings.scan_language = None;
        }
        ocr::read_in(inner.settings.scan_language.as_deref());
        App {
            pdfium,
            inner: Arc::new(Mutex::new(inner)),
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> Snapshot {
        let s = self.lock();
        let names = labels(&s.matches);
        Snapshot {
            docs: s
                .docs
                .iter()
                .map(|e| DocView {
                    id: e.id,
                    name: e.name.clone(),
                    ready: e.doc.is_some(),
                    progress: e.progress,
                    error: e.error.clone(),
                    needs_password: e.needs_password,
                    cleaned: e.doc.as_ref().map(|d| d.cleaned.clone()).unwrap_or_default(),
                    pages: e
                        .doc
                        .iter()
                        .flat_map(|d| d.pages.iter().enumerate())
                        .map(|(i, p)| PageView {
                            width: p.size.0,
                            height: p.size.1,
                            problem: p.info.problem.clone(),
                            picture: s.settings.pictures_only || e.pictures.contains(&i),
                            scanned: p.read,
                        })
                        .collect(),
                })
                .collect(),
            settings: s.settings.clone(),
            remember: s.remember,
            saved: vault::exists(),
            matches: s
                .matches
                .iter()
                .map(|m| MatchView {
                    m: m.clone(),
                    label: names.get(&m.id).cloned(),
                })
                .collect(),
            job: s.job.clone(),
            error: s.error.clone(),
            scan_current: s.scanned == Some(s.rev),
            scanned_once: s.scanned.is_some(),
            search_ms: s.search_time.map(|t| t.as_millis() as u64),
            version: env!("CARGO_PKG_VERSION"),
            edition: EDITION,
            blocked: s.blocked(),
            exports: s
                .exports
                .iter()
                .map(|(doc, e)| ExportView {
                    doc: *doc,
                    current: e.edits == s.edits && s.scanned == Some(s.rev),
                    ok: e.problems.is_empty(),
                    problems: e.problems.clone(),
                    removed: e.removed,
                    size: e.bytes.len(),
                    pages: e.text.len(),
                })
                .collect(),
            kinds: Kind::ALL
                .into_iter()
                .map(|kind| KindView {
                    kind,
                    label: kind.label(),
                })
                .collect(),
            languages: ocr::languages()
                .into_iter()
                .map(|(id, name)| LanguageView { id, name })
                .collect(),
            default_language: ocr::default_language(),
        }
    }

    pub fn add_document(&self, name: String, bytes: Vec<u8>) -> u64 {
        let id = {
            let mut s = self.lock();
            let id = s.fresh();
            s.docs.push(Entry {
                id,
                name,
                doc: None,
                bytes: Some(Arc::new(bytes)),
                progress: (0, 0),
                error: None,
                needs_password: false,
                pictures: BTreeSet::new(),
            });
            s.touch();
            id
        };
        self.open(id, None);
        id
    }

    /// Opens a waiting document in the background.
    pub fn open(&self, id: u64, password: Option<String>) {
        let app = self.clone();
        std::thread::spawn(move || {
            let Some((name, bytes)) = ({
                let mut s = app.lock();
                s.entry(id).and_then(|e| {
                    e.error = None;
                    e.needs_password = false;
                    Some((e.name.clone(), e.bytes.clone()?))
                })
            }) else {
                return;
            };
            let opened = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                Document::open(&name, &bytes, password.as_deref(), &app.pdfium, &mut |d, t| {
                    if let Some(e) = app.lock().entry(id) {
                        e.progress = (d, t);
                    }
                })
            }))
            .unwrap_or_else(|_| Err(Error::Unreadable("it's damaged".into())));
            let mut s = app.lock();
            if let Some(e) = s.entry(id) {
                match opened {
                    Ok(d) => {
                        e.doc = Some(Arc::new(d));
                        e.bytes = None;
                    }
                    Err(err) => {
                        e.needs_password =
                            matches!(err, Error::PasswordNeeded | Error::WrongPassword);
                        e.error = Some(err.to_string());
                    }
                }
            }
            s.touch();
        });
    }

    pub fn remove(&self, id: u64) {
        let mut s = self.lock();
        s.docs.retain(|e| e.id != id);
        s.matches.retain(|m| m.doc != id);
        s.exports.remove(&id);
        s.edits += 1;
    }

    pub fn reset(&self) {
        let mut s = self.lock();
        let next = s.next;
        let (settings, remember) = (s.settings.clone(), s.remember);
        let (rev, edits) = (s.rev + 1, s.edits + 1);
        *s = Inner {
            next,
            rev,
            edits,
            ..Default::default()
        };
        // Only what is remembered on purpose outlives "Start over".
        if remember {
            s.settings = settings;
            s.remember = true;
        }
        ocr::read_in(s.settings.scan_language.as_deref());
    }

    pub fn set_settings(&self, new: Settings) -> Outcome<()> {
        LocalAi::new(&new.ai_url, None).map_err(|e| e.to_string())?;
        language(&new)?;
        let mut s = self.lock();
        if s.settings == new {
            return Ok(());
        }
        // For documents opened from now on.
        ocr::read_in(new.scan_language.as_deref());
        let same_search = s.settings.terms == new.terms
            && s.settings.kinds == new.kinds
            && s.settings.rules == new.rules
            && s.settings.use_ai == new.use_ai
            && s.settings.ai_model == new.ai_model
            && s.settings.ai_url == new.ai_url;
        s.settings = new;
        s.edits += 1;
        if !same_search {
            s.touch();
        }
        if s.remember {
            vault::save(&s.settings)?;
        }
        Ok(())
    }

    pub fn remember(&self, on: bool) -> Outcome<()> {
        let mut s = self.lock();
        if on {
            vault::save(&s.settings)?;
        } else {
            vault::forget()?;
        }
        s.remember = on;
        Ok(())
    }

    pub fn set_states(&self, ids: &[u64], state: State) {
        let mut s = self.lock();
        for m in s.matches.iter_mut().filter(|m| ids.contains(&m.id)) {
            m.state = state;
        }
        s.edits += 1;
    }

    pub fn add_area(&self, doc: u64, page: usize, r: Rect) -> Outcome<u64> {
        let mut s = self.lock();
        let Some(size) = s
            .entry(doc)
            .and_then(|e| Some(e.doc.as_ref()?.pages.get(page)?.size))
        else {
            return Err("No such page.".into());
        };
        let rect = Rect::new(r.x0, r.y0, r.x1, r.y1)
            .intersection(&Rect::new(0., 0., size.0, size.1))
            .filter(|r| r.is_finite() && r.w() > 1. && r.h() > 1.)
            .ok_or("The box is too small.")?;
        let id = s.fresh();
        s.matches.push(Match {
            id,
            doc,
            page,
            kind: Kind::Area,
            text: "Drawn box".into(),
            rects: vec![rect],
            source: Source::Manual,
            state: State::Accepted,
            key: format!("area{id}"),
            why: "drawn by you".into(),
        });
        s.edits += 1;
        Ok(id)
    }

    pub fn remove_match(&self, id: u64) {
        let mut s = self.lock();
        s.matches
            .retain(|m| m.id != id || m.source != Source::Manual);
        s.edits += 1;
    }

    pub fn set_picture(&self, doc: u64, page: usize, on: bool) {
        let mut s = self.lock();
        if let Some(e) = s.entry(doc) {
            if on {
                e.pictures.insert(page);
            } else {
                e.pictures.remove(&page);
            }
        }
        s.edits += 1;
    }

    // MARK: - Scanning

    pub fn scan(&self) -> Outcome<()> {
        let (docs, settings, rev) = {
            let mut s = self.lock();
            s.begin("Searching")?;
            if s.docs.iter().any(|e| e.doc.is_none()) {
                s.job = None;
                return Err("Some documents aren't open yet.".into());
            }
            s.error = None;
            let docs: Vec<(u64, Arc<Document>)> = s
                .docs
                .iter()
                .filter_map(|e| Some((e.id, e.doc.clone()?)))
                .collect();
            (docs, s.settings.clone(), s.rev)
        };
        let app = self.clone();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let refs: Vec<(u64, &Document)> = docs.iter().map(|(i, d)| (*i, &**d)).collect();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                scan(&refs, &settings, &mut |done, total, what| {
                    app.lock().job = Some(Work {
                        what: what.into(),
                        done,
                        total,
                    });
                })
            }))
            .unwrap_or_else(|_| Err(Error::Other("Searching failed unexpectedly.".into())));
            let mut s = app.lock();
            s.job = None;
            match result {
                Ok(found) => {
                    s.merge_scan(found);
                    s.scanned = Some(rev);
                    s.search_time = Some(started.elapsed());
                }
                Err(e) => s.error = Some(format!("The search didn't finish: {e}")),
            }
        });
        Ok(())
    }

    // MARK: - Exporting

    pub fn export(&self) -> Outcome<()> {
        let (docs, matches, settings, edits) = {
            let mut s = self.lock();
            if let Some(why) = s.blocked() {
                return Err(why);
            }
            s.begin("Redacting")?;
            s.error = None;
            s.exports.clear();
            let docs: Vec<(u64, Arc<Document>, BTreeSet<usize>)> = s
                .docs
                .iter()
                .filter_map(|e| Some((e.id, e.doc.clone()?, e.pictures.clone())))
                .collect();
            (docs, s.matches.clone(), s.settings.clone(), s.edits)
        };
        let app = self.clone();
        std::thread::spawn(move || {
            let names = labels(&matches);
            let mut errors = Vec::new();
            for (n, (id, doc, pictures)) in docs.iter().enumerate() {
                let job = Job {
                    doc,
                    matches: matches.iter().filter(|m| m.doc == *id).collect(),
                    labels: &names,
                    style: settings.style,
                    pictures: (0..doc.pages.len())
                        .map(|i| settings.pictures_only || pictures.contains(&i))
                        .collect(),
                };
                let what = format!("Redacting and checking {} of {}", n + 1, docs.len());
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    export(&job, &app.pdfium, &mut |done, total| {
                        app.lock().job = Some(Work {
                            what: what.clone(),
                            done,
                            total,
                        });
                    })
                }))
                .unwrap_or_else(|_| Err(Error::Other("Redacting failed unexpectedly.".into())));
                match result {
                    Ok(x) => {
                        let view = app.pdfium.open(x.bytes.clone()).ok().map(Arc::new);
                        app.lock().exports.insert(
                            *id,
                            Exported {
                                edits,
                                bytes: Arc::new(x.bytes),
                                problems: x.problems,
                                removed: x.removed,
                                text: x.text,
                                doc: view,
                            },
                        );
                    }
                    Err(e) => errors.push(format!("{}: {e}", doc.name)),
                }
            }
            let mut s = app.lock();
            s.job = None;
            if !errors.is_empty() {
                s.error = Some(errors.join("\n"));
            }
        });
        Ok(())
    }

    /// Finished files that passed every check and are up to date.
    pub fn good_exports(&self) -> Vec<(u64, Arc<Vec<u8>>)> {
        let s = self.lock();
        let current = s.scanned == Some(s.rev);
        s.docs
            .iter()
            .filter_map(|d| {
                let e = s.exports.get(&d.id)?;
                (current && e.edits == s.edits && e.problems.is_empty())
                    .then(|| (d.id, e.bytes.clone()))
            })
            .collect()
    }
}

impl Inner {
    fn fresh(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    fn touch(&mut self) {
        self.rev += 1;
    }

    pub fn entry(&mut self, id: u64) -> Option<&mut Entry> {
        self.docs.iter_mut().find(|e| e.id == id)
    }

    fn begin(&mut self, what: &str) -> Outcome<()> {
        if self.job.is_some() {
            return Err("Something is already running.".into());
        }
        self.job = Some(Work {
            what: what.into(),
            done: 0,
            total: 0,
        });
        Ok(())
    }

    fn blocked(&self) -> Option<String> {
        if self.docs.is_empty() {
            return Some("Add a PDF first.".into());
        }
        if self.docs.iter().any(|e| e.doc.is_none()) {
            return Some("Some documents aren't open yet.".into());
        }
        if self.scanned != Some(self.rev) {
            return Some("Search first: something changed since the last search.".into());
        }
        let pending = self
            .matches
            .iter()
            .filter(|m| m.state == State::Pending)
            .count();
        if pending > 0 {
            return Some(format!(
                "{pending} {} your decision.",
                if pending == 1 { "match needs" } else { "matches need" }
            ));
        }
        if !self.settings.pictures_only {
            for e in &self.docs {
                let Some(d) = &e.doc else { continue };
                for (i, p) in d.pages.iter().enumerate() {
                    if let (Some(why), false) = (&p.info.problem, e.pictures.contains(&i)) {
                        return Some(format!(
                            "Page {} of {} has {why}. Choose to export it as a picture, or leave the document out.",
                            i + 1,
                            e.name
                        ));
                    }
                }
            }
        }
        None
    }

    /// New findings, with the decisions already made.
    fn merge_scan(&mut self, found: Vec<(u64, usize, Finding)>) {
        type Place = (u64, usize, Kind, String, i64, i64);
        let place = |doc: u64, page: usize, kind: Kind, key: &str, r: &[Rect]| -> Place {
            let (x, y) = r.first().map_or((0., 0.), |r| (r.x0, r.y0));
            (
                doc,
                page,
                kind,
                key.into(),
                (x / 3.).round() as i64,
                (y / 3.).round() as i64,
            )
        };
        let old: HashMap<Place, State> = self
            .matches
            .iter()
            .map(|m| (place(m.doc, m.page, m.kind, &m.text, &m.rects), m.state))
            .collect();
        let mut new: Vec<Match> = self
            .matches
            .iter()
            .filter(|m| m.source == Source::Manual)
            .cloned()
            .collect();
        for (doc, page, f) in found {
            let decided = old
                .get(&place(doc, page, f.kind, &f.text, &f.rects))
                .copied();
            new.push(Match {
                id: self.fresh(),
                doc,
                page,
                kind: f.kind,
                text: f.text,
                rects: f.rects,
                source: f.source,
                state: decided.unwrap_or(if f.unsure {
                    State::Pending
                } else {
                    State::Accepted
                }),
                key: f.key,
                why: f.why,
            });
        }
        self.matches = new;
        self.edits += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_languages_offered() {
        let with = |l: Option<&str>| {
            language(&Settings {
                scan_language: l.map(str::to_string),
                ..Settings::default()
            })
        };
        assert!(with(None).is_ok());
        assert!(with(Some("eng")).is_ok());
        assert!(with(Some("../eng")).is_err());
        assert!(with(Some("eng+deu")).is_err());
        for (id, _) in ocr::languages() {
            assert!(with(Some(id)).is_ok());
        }
    }
}
