//! Opens a PDF and turns it into a plain one: form fields and drawn comments
//! become part of the page, and everything that isn't page content goes
//! (metadata, attachments, scripts, bookmarks, hidden layers, edit history).
//! What is reviewed is then exactly what can be exported.

use std::collections::{BTreeMap, HashSet};

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

use crate::error::{Error, Result};
use crate::font;
use crate::geom::{Matrix, Rect};
use crate::image::{PixelEraser, strip_jpeg};
use crate::lexer::{num, write_str};
use crate::pdfium::Pdfium;
use crate::rewrite::{self, PageFacts, stream_bytes};

#[derive(Debug, Clone)]
pub struct PageInfo {
    /// The visible part of the page (page space).
    pub visible: Rect,
    pub rotate: i64,
    pub facts: PageFacts,
    /// Why the page can only be exported as a picture.
    pub problem: Option<String>,
}

pub struct Normalized {
    pub bytes: Vec<u8>,
    pub pages: Vec<PageInfo>,
    /// What was cleaned away, for people.
    pub cleaned: Vec<String>,
}

// MARK: - Opening

pub fn open(bytes: &[u8], password: Option<&str>, pdfium: &Pdfium) -> Result<Document> {
    let start = bytes.len().min(1024);
    if !bytes[..start].windows(5).any(|w| w == b"%PDF-") {
        return Err(Error::Unreadable("it isn't a PDF".into()));
    }
    let loaded = match password {
        Some(p) if !p.is_empty() => Document::load_mem_with_options(bytes, lopdf::LoadOptions::with_password(p)),
        _ => Document::load_mem(bytes),
    };
    let doc = match loaded {
        Ok(d) => d,
        Err(lopdf::Error::InvalidPassword) => {
            return Err(if password.is_some_and(|p| !p.is_empty()) {
                Error::WrongPassword
            } else {
                Error::PasswordNeeded
            });
        }
        Err(e) => {
            // Damaged: PDFium is more forgiving.
            let repaired = pdfium
                .repair(bytes.to_vec(), password.map(String::from))
                .map_err(|_| Error::Unreadable(e.to_string()))?;
            Document::load_mem(&repaired)?
        }
    };
    if doc.is_encrypted() {
        return Err(if password.is_some_and(|p| !p.is_empty()) {
            Error::WrongPassword
        } else {
            Error::PasswordNeeded
        });
    }
    Ok(doc)
}

// MARK: - Normalizing

pub fn normalize(bytes: &[u8], password: Option<&str>, pdfium: &Pdfium) -> Result<Normalized> {
    let mut doc = open(bytes, password, pdfium)?;
    let catalog = doc
        .catalog()
        .map_err(|_| Error::Unreadable("it has no catalog".into()))?
        .clone();
    let acro = catalog
        .get(b"AcroForm")
        .ok()
        .and_then(|o| font::dict_of(&doc, o))
        .cloned();
    if let Some(a) = &acro
        && a.has(b"XFA")
        && matches!(catalog.get(b"NeedsRendering"), Ok(Object::Boolean(true)))
    {
        return Err(Error::Unreadable(
            "it's an XFA form, which only Adobe Reader can show. Print it to a PDF first.".into(),
        ));
    }
    let hidden = hidden_layers(&doc, &catalog);
    let mut cleaned = list_cleaned(&doc, &catalog, &hidden);

    let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
    if page_ids.is_empty() {
        return Err(Error::Unreadable("it has no pages".into()));
    }
    let mut out_pages = Vec::new();
    let mut pages = Vec::new();
    let mut eraser = PixelEraser { pdfium };
    let (mut fields, mut comments, mut off_page) = (0, 0, 0);
    for id in &page_ids {
        let page = doc.get_dictionary(*id)?.clone();
        let visible = page_box(&doc, &page);
        let rotate = inherited(&doc, &page, b"Rotate")
            .and_then(|o| font::number(&o))
            .map_or(0, |r| (r as i64).rem_euclid(360) / 90 * 90);
        let mut resources = inherited(&doc, &page, b"Resources")
            .and_then(|o| font::dict_of(&doc, &o).cloned())
            .unwrap_or_default();
        let mut content = page_content(&doc, &page)?;
        let counts = flatten(
            &mut doc,
            &page,
            acro.as_ref(),
            &hidden,
            &mut resources,
            &mut content,
        );
        fields += counts.0;
        comments += counts.1;

        let result = rewrite::rewrite_page(
            &mut doc,
            &content,
            &resources,
            visible,
            &[],
            &hidden,
            &mut eraser,
        );
        let (content, resources, facts, problem) = match result {
            Ok(r) => (r.content, r.resources, r.facts, None),
            Err(Error::Unsupported(why)) => {
                (content, resources, PageFacts::default(), Some(why))
            }
            Err(e) => return Err(e),
        };
        off_page += facts.letters_removed;
        out_pages.push(OutPage {
            content,
            resources,
            visible,
            rotate,
            group: page.get(b"Group").ok().cloned(),
        });
        pages.push(PageInfo {
            visible,
            rotate,
            facts,
            problem,
        });
    }
    if fields > 0 {
        cleaned.push(plural(fields, "form field", "form fields") + " made part of the page");
    }
    if comments > 0 {
        cleaned.push(plural(comments, "comment or link", "comments or links"));
    }
    if off_page > 0 {
        cleaned.push(plural(off_page, "invisible letter", "invisible letters"));
    }
    if bytes.windows(5).filter(|w| w == b"%%EOF").count() > 1 {
        cleaned.push("earlier versions of the file".into());
    }
    let bytes = finish(doc, out_pages)?;
    Ok(Normalized {
        bytes,
        pages,
        cleaned,
    })
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Things that go, for the person to see.
fn list_cleaned(doc: &Document, catalog: &Dictionary, hidden: &HashSet<ObjectId>) -> Vec<String> {
    let mut out = Vec::new();
    if doc.trailer.has(b"Info") || catalog.has(b"Metadata") {
        out.push("document properties (author, title, dates, software)".into());
    }
    let names = catalog
        .get(b"Names")
        .ok()
        .and_then(|o| font::dict_of(doc, o));
    if names.is_some_and(|n| n.has(b"EmbeddedFiles")) || catalog.has(b"AF") {
        out.push("attached files".into());
    }
    if names.is_some_and(|n| n.has(b"JavaScript"))
        || catalog.has(b"OpenAction")
        || catalog.has(b"AA")
    {
        out.push("scripts and actions".into());
    }
    if catalog.has(b"Outlines") {
        out.push("bookmarks".into());
    }
    if catalog.has(b"StructTreeRoot") {
        out.push("accessibility text".into());
    }
    if !hidden.is_empty() {
        out.push(plural(hidden.len(), "hidden layer", "hidden layers"));
    }
    out
}

// MARK: - Pages

pub fn inherited(doc: &Document, page: &Dictionary, key: &[u8]) -> Option<Object> {
    let mut d = page;
    for _ in 0..32 {
        if let Some(o) = font::get(doc, d, key) {
            return Some(o.clone());
        }
        d = d.get(b"Parent").ok().and_then(|p| font::dict_of(doc, p))?;
    }
    None
}

fn page_box(doc: &Document, page: &Dictionary) -> Rect {
    let rect = |key: &[u8]| {
        inherited(doc, page, key)
            .and_then(|o| font::numbers(doc, &o))
            .filter(|v| v.len() == 4)
            .map(|v| Rect::new(v[0], v[1], v[2], v[3]))
            .filter(|r| r.area() > 1.)
    };
    let media = rect(b"MediaBox").unwrap_or(Rect::new(0., 0., 612., 792.));
    rect(b"CropBox")
        .and_then(|c| c.intersection(&media))
        .unwrap_or(media)
}

pub fn page_content(doc: &Document, page: &Dictionary) -> Result<Vec<u8>> {
    let streams: Vec<&Stream> = match font::get(doc, page, b"Contents") {
        Some(Object::Stream(s)) => vec![s],
        Some(Object::Array(a)) => a
            .iter()
            .filter_map(|o| match font::deref(doc, o) {
                Object::Stream(s) => Some(s),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    for s in streams {
        out.extend(stream_bytes(s)?);
        out.push(b'\n');
    }
    Ok(out)
}

// MARK: - Hidden layers

fn hidden_layers(doc: &Document, catalog: &Dictionary) -> HashSet<ObjectId> {
    let mut out = HashSet::new();
    let Some(props) = catalog
        .get(b"OCProperties")
        .ok()
        .and_then(|o| font::dict_of(doc, o))
    else {
        return out;
    };
    let ids = |d: &Dictionary, key: &[u8]| -> Vec<ObjectId> {
        match font::get(doc, d, key) {
            Some(Object::Array(a)) => a.iter().filter_map(|o| o.as_reference().ok()).collect(),
            _ => Vec::new(),
        }
    };
    let Some(d) = props.get(b"D").ok().and_then(|o| font::dict_of(doc, o)) else {
        return out;
    };
    let off = font::get(doc, d, b"BaseState")
        .and_then(|o| o.as_name().ok())
        .is_some_and(|n| n == b"OFF");
    if off {
        out.extend(ids(props, b"OCGs"));
        for id in ids(d, b"ON") {
            out.remove(&id);
        }
    }
    out.extend(ids(d, b"OFF"));
    out
}

// MARK: - Form fields and comments

/// Draws the page's annotations into its content. Returns how many form
/// fields were drawn and how many other annotations were removed.
fn flatten(
    doc: &mut Document,
    page: &Dictionary,
    acro: Option<&Dictionary>,
    hidden: &HashSet<ObjectId>,
    resources: &mut Dictionary,
    content: &mut Vec<u8>,
) -> (usize, usize) {
    let annots: Vec<Dictionary> = match font::get(doc, page, b"Annots") {
        Some(Object::Array(a)) => a
            .iter()
            .filter_map(|o| font::dict_of(doc, o).cloned())
            .collect(),
        _ => return (0, 0),
    };
    let mut xobjects = resources
        .get(b"XObject")
        .ok()
        .and_then(|o| font::dict_of(doc, o))
        .cloned()
        .unwrap_or_default();
    let mut added = Vec::new();
    let (mut fields, mut removed) = (0, 0);
    let mut need_font = false;
    for (i, a) in annots.iter().enumerate() {
        let subtype = a.get(b"Subtype").ok().and_then(|o| o.as_name().ok());
        let flags = font::get(doc, a, b"F").and_then(font::number).unwrap_or(0.) as i64;
        let layer_off = matches!(a.get(b"OC"), Ok(Object::Reference(id)) if hidden.contains(id));
        let drawn = matches!(
            subtype,
            Some(
                b"Widget" | b"FreeText" | b"Ink" | b"Stamp" | b"Line" | b"Square" | b"Circle"
                    | b"Polygon" | b"PolyLine" | b"Highlight" | b"Underline" | b"StrikeOut"
                    | b"Squiggly" | b"Caret"
            )
        );
        if !drawn || flags & (2 | 32) != 0 || layer_off {
            if subtype != Some(b"Popup") {
                removed += 1;
            }
            continue;
        }
        let Some(r) = a
            .get(b"Rect")
            .ok()
            .and_then(|o| font::numbers(doc, o))
            .filter(|v| v.len() == 4)
            .map(|v| Rect::new(v[0], v[1], v[2], v[3]))
        else {
            continue;
        };
        let widget = subtype == Some(b"Widget");
        if widget {
            fields += 1;
        }
        let field = widget.then(|| field_info(doc, a, acro)).flatten();
        let regenerate = acro.is_some_and(|f| {
            matches!(font::get(doc, f, b"NeedAppearances"), Some(Object::Boolean(true)))
        });
        match (appearance(doc, a), field) {
            (Some(ap), None) => draw_form(doc, ap, r, acro, i, &mut xobjects, &mut added),
            (Some(ap), Some(f)) if !regenerate || f.value.is_empty() => {
                draw_form(doc, ap, r, acro, i, &mut xobjects, &mut added)
            }
            (_, Some(f)) if !f.value.is_empty() => {
                need_font = true;
                draw_field(&f, r, &mut added);
            }
            _ => {}
        }
    }
    if added.is_empty() {
        return (fields, removed);
    }
    resources.set("XObject", xobjects);
    if need_font {
        let mut fonts = resources
            .get(b"Font")
            .ok()
            .and_then(|o| font::dict_of(doc, o))
            .cloned()
            .unwrap_or_default();
        fonts.set("RdHelv", helvetica());
        resources.set("Font", fonts);
    }
    // The page's own graphics state must not leak into what is added.
    let mut whole = b"q\n".to_vec();
    whole.append(content);
    whole.extend(b"\nQ\n");
    // Unbalanced pages leave levels open; the rewriter closes them.
    whole.extend(added);
    *content = whole;
    (fields, removed)
}

pub fn helvetica() -> Dictionary {
    dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    }
}

fn appearance(doc: &Document, a: &Dictionary) -> Option<Object> {
    let ap = font::dict_of(doc, a.get(b"AP").ok()?)?;
    let n = ap.get(b"N").ok()?;
    match font::deref(doc, n) {
        Object::Stream(_) => Some(n.clone()),
        Object::Dictionary(states) => {
            let state = font::get(doc, a, b"AS")?.as_name().ok()?;
            let o = states.get(state).ok()?;
            matches!(font::deref(doc, o), Object::Stream(_)).then(|| o.clone())
        }
        _ => None,
    }
}

fn draw_form(
    doc: &mut Document,
    ap: Object,
    r: Rect,
    acro: Option<&Dictionary>,
    index: usize,
    xobjects: &mut Dictionary,
    out: &mut Vec<u8>,
) {
    let Object::Stream(mut s) = font::deref(doc, &ap).clone() else {
        return;
    };
    let nums = |k: &[u8], n: usize| {
        s.dict
            .get(k)
            .ok()
            .and_then(|o| font::numbers(doc, o))
            .filter(|v| v.len() == n)
    };
    let bbox = nums(b"BBox", 4).map_or(Rect::new(0., 0., r.w(), r.h()), |v| {
        Rect::new(v[0], v[1], v[2], v[3])
    });
    let m = nums(b"Matrix", 6).map_or(Matrix::ID, |m| {
        Matrix::new(m[0], m[1], m[2], m[3], m[4], m[5])
    });
    let t = m.map_rect(&bbox);
    if t.w() < 1e-6 || t.h() < 1e-6 {
        return;
    }
    let (sx, sy) = (r.w() / t.w(), r.h() / t.h());
    s.dict.set("Subtype", Object::Name(b"Form".to_vec()));
    if !s.dict.has(b"BBox") {
        s.dict.set(
            "BBox",
            vec![0.into(), 0.into(), (r.w() as f32).into(), (r.h() as f32).into()],
        );
    }
    if !s.dict.has(b"Resources")
        && let Some(dr) = acro.and_then(|a| a.get(b"DR").ok())
    {
        s.dict.set("Resources", dr.clone());
    }
    let id = doc.add_object(s);
    let mut name = format!("RdField{index}");
    while xobjects.has(name.as_bytes()) {
        name.push('x');
    }
    xobjects.set(name.clone(), Object::Reference(id));
    out.extend(
        format!(
            "q {} 0 0 {} {} {} cm /{name} Do Q\n",
            num(sx),
            num(sy),
            num(r.x0 - t.x0 * sx),
            num(r.y0 - t.y0 * sy)
        )
        .bytes(),
    );
}

struct Field {
    value: Vec<u8>,
    size: f64,
    comb: Option<usize>,
    multiline: bool,
}

/// A text or choice field's value (its parents' if it has none).
fn field_info(doc: &Document, a: &Dictionary, acro: Option<&Dictionary>) -> Option<Field> {
    let kind = inherited(doc, a, b"FT")?;
    if !matches!(kind.as_name().ok(), Some(b"Tx" | b"Ch")) {
        return None;
    }
    let value = match inherited(doc, a, b"V") {
        Some(Object::String(s, _)) => win_ansi(&s),
        _ => Vec::new(),
    };
    let flags = inherited(doc, a, b"Ff")
        .and_then(|o| font::number(&o))
        .unwrap_or(0.) as i64;
    let da = inherited(doc, a, b"DA")
        .or_else(|| acro.and_then(|f| font::get(doc, f, b"DA")).cloned())
        .and_then(|o| o.as_str().ok().map(|s| String::from_utf8_lossy(s).to_string()))
        .unwrap_or_default();
    let toks: Vec<&str> = da.split_whitespace().collect();
    let size = toks
        .iter()
        .position(|t| *t == "Tf")
        .and_then(|i| toks.get(i.checked_sub(1)?)?.parse().ok())
        .unwrap_or(0.);
    let comb = (flags & (1 << 24) != 0)
        .then(|| inherited(doc, a, b"MaxLen").and_then(|o| font::number(&o)))
        .flatten()
        .map(|n| n as usize)
        .filter(|n| *n > 0);
    Some(Field {
        value,
        size,
        comb,
        multiline: flags & (1 << 12) != 0,
    })
}

fn win_ansi(s: &[u8]) -> Vec<u8> {
    let text: String = if s.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = s[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        s.iter().map(|&b| b as char).collect()
    };
    text.chars()
        .map(|c| match c as u32 {
            n @ 0..=255 => n as u8,
            0x2019 => 0x92,
            0x2013 => 0x96,
            0x2014 => 0x97,
            0x20AC => 0x80,
            _ => b'?',
        })
        .collect()
}

fn draw_field(f: &Field, r: Rect, out: &mut Vec<u8>) {
    let size = if f.size > 0. {
        f.size
    } else {
        (r.h() * 0.7).clamp(4., 12.)
    };
    out.extend(format!("q 0 g BT /RdHelv {} Tf\n", num(size)).bytes());
    let mut put = |x: f64, y: f64, s: &[u8]| {
        out.extend(format!("1 0 0 1 {} {} Tm ", num(x), num(y)).bytes());
        write_str(s, out);
        out.extend(b" Tj\n");
    };
    let mid = r.cy() - size * 0.35;
    if let Some(n) = f.comb {
        let cell = r.w() / n as f64;
        for (i, b) in f.value.iter().enumerate() {
            put(r.x0 + cell * (i as f64 + 0.5) - size * 0.28, mid, &[*b]);
        }
    } else if f.multiline {
        let lines = f.value.split(|&b| b == b'\n' || b == b'\r');
        for (i, line) in lines.filter(|l| !l.is_empty()).enumerate() {
            put(r.x0 + 2., r.y1 - size * (1.1 + 1.15 * i as f64), line);
        }
    } else {
        put(r.x0 + 2., mid, &f.value);
    }
    out.extend(b"ET Q\n");
}

// MARK: - Writing

pub struct OutPage {
    pub content: Vec<u8>,
    pub resources: Dictionary,
    pub visible: Rect,
    pub rotate: i64,
    pub group: Option<Object>,
}

/// Keys that can hold copies of content or information about its origin.
const DROP_KEYS: &[&[u8]] = &[
    b"Metadata",
    b"PieceInfo",
    b"LastModified",
    b"Alternates",
    b"OPI",
    b"StructParent",
    b"StructParents",
    b"AF",
    b"OC",
    b"Ref",
    b"Thumb",
    b"PtData",
    b"Measure",
];

/// Writes a new PDF with these pages and nothing else.
pub fn finish(mut doc: Document, pages: Vec<OutPage>) -> Result<Vec<u8>> {
    let tree = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    let count = pages.len() as i64;
    for p in pages {
        let contents = doc.add_object(Stream::new(Dictionary::new(), p.content));
        let v = p.visible;
        let mut d = dictionary! {
            "Type" => "Page",
            "Parent" => tree,
            "MediaBox" => [v.x0, v.y0, v.x1, v.y1]
                .iter()
                .map(|n| Object::Real(*n as f32))
                .collect::<Vec<_>>(),
            "Resources" => p.resources,
            "Contents" => contents,
        };
        if p.rotate != 0 {
            d.set("Rotate", p.rotate);
        }
        if let Some(g) = p.group {
            d.set("Group", g);
        }
        kids.push(doc.add_object(d).into());
    }
    doc.objects.insert(
        tree,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
    doc.trailer = dictionary! { "Root" => root };

    for o in doc.objects.values_mut() {
        scrub(o, 0);
    }
    // A fresh document, so nothing unreferenced can come along.
    let mut new = Document::with_version("1.7");
    let mut map = BTreeMap::new();
    let root = copy_all(&doc, &mut new, root, &mut map);
    new.trailer.set("Root", root);
    new.compress();
    let mut out = Vec::new();
    new.save_to(&mut out)
        .map_err(|e| Error::Other(e.to_string()))?;
    Ok(out)
}

fn scrub(o: &mut Object, depth: usize) {
    if depth > 64 {
        return;
    }
    match o {
        Object::Array(a) => a.iter_mut().for_each(|x| scrub(x, depth + 1)),
        Object::Dictionary(d) => scrub_dict(d, depth),
        Object::Stream(s) => {
            scrub_dict(&mut s.dict, depth);
            let jpeg = s
                .dict
                .get(b"Filter")
                .is_ok_and(|f| match f {
                    Object::Name(n) => n == b"DCTDecode",
                    Object::Array(a) => {
                        a.len() == 1 && a[0].as_name().is_ok_and(|n| n == b"DCTDecode")
                    }
                    _ => false,
                });
            if jpeg && let Some(clean) = strip_jpeg(&s.content) {
                s.set_content(clean);
            }
        }
        _ => {}
    }
}

fn scrub_dict(d: &mut Dictionary, depth: usize) {
    for k in DROP_KEYS {
        d.remove(k);
    }
    for (_, v) in d.iter_mut() {
        scrub(v, depth + 1);
    }
}

/// Copies an object and all it refers to, without recursion.
fn copy_all(
    from: &Document,
    to: &mut Document,
    root: ObjectId,
    map: &mut BTreeMap<ObjectId, ObjectId>,
) -> ObjectId {
    let first = to.new_object_id();
    map.insert(root, first);
    let mut todo = vec![root];
    while let Some(id) = todo.pop() {
        let mut o = from.objects.get(&id).cloned().unwrap_or(Object::Null);
        remap(&mut o, &mut |r| {
            *map.entry(r).or_insert_with(|| {
                todo.push(r);
                to.new_object_id()
            })
        });
        to.objects.insert(map[&id], o);
    }
    first
}

fn remap(o: &mut Object, f: &mut impl FnMut(ObjectId) -> ObjectId) {
    match o {
        Object::Reference(id) => *id = f(*id),
        Object::Array(a) => a.iter_mut().for_each(|x| remap(x, f)),
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, v)| remap(v, f)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|(_, v)| remap(v, f)),
        _ => {}
    }
}
