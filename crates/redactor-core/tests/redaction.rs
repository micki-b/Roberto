//! Whole documents: open, find, accept everything, export, check.
//! Needs scripts/fetch-pdfium.sh and scripts/make_fixtures.py; on Windows (or
//! with the `tesseract` feature) scripts/fetch-tesseract.sh too.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use redactor_core::detect::Kind;
use redactor_core::detect::terms::Term;
use redactor_core::export::{Export, Job, export};
use redactor_core::pdfium::Pdfium;
use redactor_core::session::{Document, Match, Settings, State, Style, labels, scan};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pdfium() -> &'static Pdfium {
    static P: OnceLock<Pdfium> = OnceLock::new();
    P.get_or_init(|| {
        // Where pages are read with Tesseract (scripts/fetch-tesseract.sh).
        redactor_core::ocr::use_data(&root().join("vendor/tessdata"));
        Pdfium::load(&root().join("vendor/pdfium")).expect("run scripts/fetch-pdfium.sh")
    })
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(root().join("fixtures/out").join(name)).expect("run scripts/make_fixtures.py")
}

fn settings() -> Settings {
    let t = |kind, text: &str| Term { kind, text: text.into() };
    Settings {
        terms: vec![
            t(Kind::Person, "Jordan Q Sample"),
            t(Kind::Person, "Alex R Sample"),
            t(Kind::Person, "Casey Sample"),
            t(Kind::Person, "Zoe Muller-O'Neil"),
            t(Kind::Address, "1234 N Elm Street Apt 5B, Springfield, IL 62704"),
        ],
        ..Default::default()
    }
}

struct Run {
    doc: Document,
    matches: Vec<Match>,
    out: Export,
}

fn run_with(name: &str, password: Option<&str>, s: &Settings, pictures: bool) -> Run {
    let doc = Document::open(name, &fixture(name), password, pdfium(), &mut |_, _| {}).unwrap();
    let found = scan(&[(1, &doc)], s, &mut |_, _, _| {}).unwrap();
    let matches: Vec<Match> = found
        .into_iter()
        .enumerate()
        .map(|(i, (d, page, f))| Match {
            id: i as u64,
            doc: d,
            page,
            kind: f.kind,
            text: f.text,
            rects: f.rects,
            source: f.source,
            state: State::Accepted,
            key: f.key,
            why: f.why,
        })
        .collect();
    let names = labels(&matches);
    let job = Job {
        doc: &doc,
        matches: matches.iter().collect(),
        labels: &names,
        style: s.style,
        pictures: vec![pictures; doc.pages.len()],
    };
    let out = export(&job, pdfium(), &mut |_, _| {}).unwrap();
    if let Ok(dir) = std::env::var("REDACTOR_TEST_OUT") {
        let style = format!("{:?}", s.style).to_lowercase();
        let file = format!("{}-{style}{}.pdf", name.trim_end_matches(".pdf"), if pictures { "-pictures" } else { "" });
        std::fs::write(PathBuf::from(dir).join(file), &out.bytes).unwrap();
    }
    Run { doc, matches, out }
}

fn run(name: &str) -> Run {
    run_with(name, None, &settings(), false)
}

/// Everything in the file, unpacked, must be free of these.
fn assert_clean(r: &Run, secrets: &[&str]) {
    assert!(
        r.out.problems.is_empty(),
        "{:?}\n{}",
        r.out.problems,
        r.matches.iter().map(|m| format!("{} {:?} {} | {}", m.page, m.kind, m.text, m.why)).collect::<Vec<_>>().join("\n")
    );
    let pdf = lopdf::Document::load_mem(&r.out.bytes).unwrap();
    let mut all = Vec::new();
    for o in pdf.objects.values() {
        all.extend(format!("{o:?}").into_bytes());
        if let lopdf::Object::Stream(s) = o {
            all.extend(s.decompressed_content().unwrap_or_else(|_| s.content.clone()));
        }
    }
    let text = r.out.text.join("\n");
    for s in secrets {
        assert!(!text.to_lowercase().contains(&s.to_lowercase()), "{s} in text:\n{text}");
        let hex: String = s.bytes().map(|b| format!("{b:02X}")).collect();
        for n in [s.as_bytes().to_vec(), hex.into_bytes()] {
            assert!(!all.windows(n.len()).any(|w| w == n), "{s} inside the file");
        }
    }
}

fn kinds(r: &Run) -> HashMap<Kind, usize> {
    let mut m = HashMap::new();
    for x in &r.matches {
        *m.entry(x.kind).or_default() += 1;
    }
    m
}

const SECRETS: &[&str] = &[
    "Jordan", "Sample,", "Alex R", "219-09-9999", "219099999", "078 05 1120", "Elm Street",
];

/// The check looks for accepted names of four letters or more everywhere, so
/// the search has to offer them wherever they are.
#[test]
fn a_short_name_found_once_is_offered_everywhere() {
    let s = Settings::default();
    let doc = Document::open("s.pdf", &fixture("short_name.pdf"), None, pdfium(), &mut |_, _| {}).unwrap();
    let found = scan(&[(1, &doc)], &s, &mut |_, _, _| {}).unwrap();
    // Only a guess that it's the same: the person decides.
    assert!(found.iter().any(|(_, page, f)| *page == 1 && f.text == "Nora" && f.unsure));
    assert_clean(&run_with("short_name.pdf", None, &s, false), &["Nora"]);
}

#[test]
fn flat_return() {
    let r = run("flat.pdf");
    assert_clean(&r, SECRETS);
    let k = kinds(&r);
    for want in [Kind::Person, Kind::Ssn, Kind::Ein, Kind::Address, Kind::Bank, Kind::Pin, Kind::Phone,
        Kind::Email, Kind::Ptin, Kind::Preparer, Kind::Employer, Kind::Barcode] {
        assert!(k.contains_key(&want), "{want:?} not found: {k:?}");
    }
    let t = r.out.text.join("\n");
    // Amounts and the form stay.
    for keep in ["94,281.", "112,904.", "Total income", "4,310.22", "1,207.", "94281.00", "{PERSON_1}", "{SSN_1}", "sample size was 12"] {
        assert!(t.contains(keep), "{keep} missing:\n{t}");
    }
    // Wherever the taxpayer's SSN is, it has one label.
    let ids = labels(&r.matches);
    let ssns: std::collections::HashSet<&String> = r.matches.iter()
        .filter(|m| m.kind == Kind::Ssn && m.key == "219099999").map(|m| &ids[&m.id]).collect();
    assert_eq!(ssns.len(), 1);
    for gone in ["Robin", "Quill", "Gull Point", "Wharf", "Harbor Bank", "0143", "021000021", "482913"] {
        assert!(!t.contains(gone), "{gone} left:\n{t}");
    }
}

#[test]
fn boxes_without_any_typed_text() {
    let r = run_with("grid.pdf", None, &Settings::default(), false);
    assert_clean(&r, &["JORDAN", "SAMPLE", "ALEX", "OTHERNAME", "CASEY", "Robin", "Testperson",
        "219099999", "078051120", "042103580", "062360749"]);
    let t = r.out.text.join("\n");
    for keep in ["Daughter", "Son", "Your first name", "(3) SSN"] {
        assert!(t.contains(keep), "{keep} missing:\n{t}");
    }
}

#[test]
fn printed_words_are_not_names() {
    let doc = Document::open("e", &fixture("empty.pdf"), None, pdfium(), &mut |_, _| {}).unwrap();
    let mut s = Settings::default();
    // Not even as part of a typed name; the whole of it still counts.
    s.terms.push(Term { kind: Kind::Person, text: "Vi Other".into() });
    let found = scan(&[(1, &doc)], &s, &mut |_, _, _| {}).unwrap();
    let texts: Vec<_> = found.iter().map(|f| (f.2.kind, &f.2.text, &f.2.why)).collect();
    assert!(texts.is_empty(), "{texts:?}");
}

#[test]
fn styles_and_pictures() {
    for style in [Style::Word, Style::Stripe] {
        let r = run_with("flat.pdf", None, &Settings { style, ..settings() }, false);
        assert_clean(&r, SECRETS);
        assert_eq!(r.out.text.join("").contains("{REDACTED}"), style == Style::Word);
    }
    let r = run_with("flat.pdf", None, &settings(), true);
    assert_clean(&r, SECRETS);
}

#[test]
fn form_fields() {
    let r = run("acroform.pdf");
    assert_clean(&r, SECRETS);
    assert!(r.doc.cleaned.iter().any(|c| c.contains("form field")), "{:?}", r.doc.cleaned);
}

#[test]
fn hostile() {
    let r = run("hostile.pdf");
    assert_clean(&r, &["Jordan", "jordan.sample", "219-09-9999", "Hidden layer", "Offpage", "app.alert", "Edited", "Alex"]);
    let t = r.out.text.join("\n");
    for keep in ["4,310.22", "tail stays", "Spanned text", "kept", "Plain"] {
        assert!(t.contains(keep), "{keep} missing:\n{t}");
    }
    for c in ["attached", "scripts", "bookmarks", "properties", "hidden layer", "earlier versions"] {
        assert!(r.doc.cleaned.iter().any(|x| x.contains(c)), "{c}: {:?}", r.doc.cleaned);
    }
    // The font used only for removed text is gone, too.
    let pdf = lopdf::Document::load_mem(&r.out.bytes).unwrap();
    assert!(!format!("{:?}", pdf.objects).contains("Times-Roman"));
}

#[test]
fn scans() {
    for f in ["scan_jpeg.pdf", "scan_g4.pdf", "scan_strips.pdf"] {
        let r = run(f);
        assert_clean(&r, &["219-09", "Jordan", "12-3456789", "Gull", "Elm"]);
        let t = r.out.text.join("\n");
        assert!(t.contains("94281"), "{f}: {t}");
        assert!(r.matches.iter().any(|m| m.kind == Kind::Signature), "{f}: no signature");
    }
}

#[test]
fn rotated_and_cropped() {
    let r = run("rotated.pdf");
    assert_clean(&r, SECRETS);
    assert_eq!(r.out.text.len(), 4);
    for (i, t) in r.out.text.iter().enumerate() {
        assert!(t.contains("94,281."), "page {}: {t}", i + 1);
        assert!(t.contains("{SSN_"), "page {}: {t}", i + 1);
    }
}

#[test]
fn composite_fonts() {
    let r = run("type0.pdf");
    assert_clean(&r, &["Jordan", "219-09-9999", "Wharf", "Neil"]);
    let t = r.out.text.join("\n");
    assert!(t.contains("94,281.00") && t.contains("4,310.22"), "{t}");
}

#[test]
fn unsupported_pages_stop_the_export() {
    let doc = Document::open("u", &fixture("unsupported.pdf"), None, pdfium(), &mut |_, _| {}).unwrap();
    assert!(doc.pages[0].info.problem.is_some());
    let none = HashMap::new();
    let mut job = Job { doc: &doc, matches: vec![], labels: &none, style: Style::Word, pictures: vec![false] };
    assert!(export(&job, pdfium(), &mut |_, _| {}).is_err());
    job.pictures = vec![true];
    assert!(export(&job, pdfium(), &mut |_, _| {}).is_ok());
}

#[test]
fn passwords() {
    use redactor_core::error::Error;
    let open = |p| Document::open("e", &fixture("encrypted.pdf"), p, pdfium(), &mut |_, _| {});
    assert!(matches!(open(None), Err(Error::PasswordNeeded)));
    assert!(matches!(open(Some("wrong")), Err(Error::WrongPassword)));
    assert_eq!(open(Some("open sesame")).unwrap().pages.len(), 3);
    let r = run("restricted.pdf");
    assert_clean(&r, SECRETS);
}

#[test]
fn leftovers_are_caught() {
    // An accepted match whose place is wrong: the check must notice.
    let doc = Document::open("f", &fixture("flat.pdf"), None, pdfium(), &mut |_, _| {}).unwrap();
    let found = scan(&[(1, &doc)], &settings(), &mut |_, _, _| {}).unwrap();
    let (_, page, f) = found.into_iter().find(|f| f.2.kind == Kind::Ssn).unwrap();
    let m = Match {
        id: 1, doc: 1, page, kind: f.kind, text: f.text,
        rects: vec![redactor_core::geom::Rect::new(1., 1., 2., 2.)],
        source: f.source, state: State::Accepted, key: f.key, why: String::new(),
    };
    let ids = labels(std::slice::from_ref(&m));
    let job = Job { doc: &doc, matches: vec![&m], labels: &ids, style: Style::Stripe, pictures: vec![false; 3] };
    let e = export(&job, pdfium(), &mut |_, _| {}).unwrap();
    assert!(!e.problems.is_empty());
}
