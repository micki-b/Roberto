//! Writes the redacted PDF, then checks it.

use lopdf::{Dictionary, Document as Pdf, Object, Stream, dictionary};
use serde::Serialize;

use crate::detect::Kind;
use crate::detect::terms::Searcher;
use crate::detect::{Finding, Source, covered, key_of};
use crate::error::{Error, Result};
use crate::font;
use crate::geom::{Rect, display_matrix};
use crate::image::{PixelEraser, add_flate, encode_jpeg};
use crate::lexer::{num, write_str};
use crate::normalize::{OutPage, finish, helvetica, inherited, page_content};
use crate::pdfium::Pdfium;
use crate::rewrite::rewrite_page;
use crate::session::{Document, Match, Page, State, Style, read_page, SHORTEST};
use crate::std14;

const PICTURE_SCALE: f64 = 200. / 72.;
/// Replacements come in multiples of this width (points), where there is
/// room, so they don't show how long the original was.
const WIDTH_STEP: f64 = 36.;

// MARK: - What to do

pub struct Job<'a> {
    pub doc: &'a Document,
    pub matches: Vec<&'a Match>,
    pub labels: &'a std::collections::HashMap<u64, String>,
    pub style: Style,
    /// Pages to export as pictures (those with problems must be here).
    pub pictures: Vec<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    /// From 1.
    pub page: usize,
    pub what: String,
}

pub struct Export {
    pub bytes: Vec<u8>,
    /// Empty if every check passed.
    pub problems: Vec<Problem>,
    pub removed: usize,
    /// The text of the result, page by page.
    pub text: Vec<String>,
}

/// One replacement on a page (display space).
#[derive(Debug, Clone)]
struct Patch {
    rect: Rect,
    label: Option<String>,
    /// Which way the label runs, like the text it replaces.
    turn: u8,
}

// MARK: - Exporting

pub fn export(job: &Job, pdfium: &Pdfium, on_page: &mut dyn FnMut(usize, usize)) -> Result<Export> {
    let total = job.doc.pages.len();
    for (i, p) in job.doc.pages.iter().enumerate() {
        if let (Some(why), false) = (&p.info.problem, job.pictures[i]) {
            return Err(Error::Other(format!(
                "Page {} has {why}, so it can only be exported as a picture.",
                i + 1
            )));
        }
    }
    let mut pdf = Pdf::load_mem(&job.doc.bytes)?;
    let ids: Vec<_> = pdf.get_pages().into_values().collect();
    if ids.len() != total {
        return Err(Error::Other("The document changed while exporting.".into()));
    }
    let mut eraser = PixelEraser { pdfium };
    let mut out_pages = Vec::new();
    let mut patches = Vec::new();
    for (i, page) in job.doc.pages.iter().enumerate() {
        on_page(i, total * 2);
        let list = plan(job, i, page);
        let inv = page
            .display
            .inverse()
            .ok_or_else(|| Error::Other("A page has no size.".into()))?;
        let rects: Vec<Rect> = list.iter().map(|p| inv.map_rect(&p.rect)).collect();
        let dict = pdf.get_dictionary(ids[i])?.clone();
        let (mut content, mut resources) = if job.pictures[i] {
            picture_page(&mut pdf, job.doc, i, page, &list)?
        } else {
            let res = inherited(&pdf, &dict, b"Resources")
                .and_then(|o| font::dict_of(&pdf, &o).cloned())
                .unwrap_or_default();
            let content = page_content(&pdf, &dict)?;
            let r = rewrite_page(
                &mut pdf,
                &content,
                &res,
                page.info.visible,
                &rects,
                &Default::default(),
                &mut eraser,
            )?;
            (r.content, r.resources)
        };
        overlay(&mut pdf, page, &list, &mut content, &mut resources);
        out_pages.push(OutPage {
            content,
            resources,
            visible: page.info.visible,
            rotate: page.info.rotate,
            group: dict.get(b"Group").ok().cloned(),
        });
        patches.push(list);
    }
    let bytes = finish(pdf, out_pages)?;
    let (problems, text) = verify(job, &bytes, &patches, pdfium, &mut |i| {
        on_page(total + i, total * 2)
    })?;
    Ok(Export {
        bytes,
        problems,
        removed: job
            .matches
            .iter()
            .filter(|m| m.state == State::Accepted)
            .count(),
        text,
    })
}

/// Where the page's replacements go and what they say.
fn plan(job: &Job, index: usize, page: &Page) -> Vec<Patch> {
    let accepted: Vec<&&Match> = job
        .matches
        .iter()
        .filter(|m| m.page == index && m.state == State::Accepted)
        .collect();
    let gone: Vec<Rect> = accepted.iter().flat_map(|m| m.rects.clone()).collect();
    let full = Rect::new(0., 0., page.size.0, page.size.1);
    // What a wider replacement must not cover.
    let obstacles: Vec<Rect> = page
        .text
        .chars
        .iter()
        .filter(|c| !c.ch.trim().is_empty())
        .filter(|c| !gone.iter().any(|g| g.contains(c.rect.cx(), c.rect.cy())))
        .map(|c| c.rect)
        .chain(
            page.info
                .facts
                .vlines
                .iter()
                .filter(|_| page.info.rotate == 0)
                .map(|&(x, y0, y1)| page.display.map_rect(&Rect::new(x, y0, x + 0.1, y1))),
        )
        .collect();
    let mut out: Vec<Patch> = Vec::new();
    for m in accepted {
        let label = match job.style {
            Style::Word => Some("{REDACTED}".to_string()),
            Style::Labels => job.labels.get(&m.id).cloned(),
            Style::Stripe => None,
        };
        let region = matches!(
            m.kind,
            Kind::Barcode | Kind::Signature | Kind::Picture | Kind::Area
        );
        for r in &m.rects {
            let mut r = if region { *r } else { r.grow(0.5, 0.3) };
            if covered(&[r], &out.iter().map(|p| p.rect).collect::<Vec<_>>()) > 0.98 {
                continue;
            }
            let turn = turn_of(page, &r);
            if !region && turn == 0 {
                let mut want = (r.w() / WIDTH_STEP).ceil() * WIDTH_STEP;
                if let Some(l) = &label {
                    let needed = text_width(l) * (r.h() * 0.7).min(9.) + 2.;
                    want = want.max((needed / WIDTH_STEP).ceil() * WIDTH_STEP);
                }
                let mut limit = (r.x0 + want).min(full.x1 - 2.);
                for o in obstacles.iter().chain(out.iter().map(|p| &p.rect)) {
                    if o.y0 < r.y1 - 0.5 && o.y1 > r.y0 + 0.5 && o.x1 > r.x1 && o.cx() > r.x1 {
                        limit = limit.min(o.x0 - 1.5);
                    }
                }
                r.x1 = r.x1.max(limit);
            }
            let Some(rect) = r.intersection(&full) else {
                continue;
            };
            out.push(Patch {
                rect,
                label: label.clone(),
                turn,
            });
        }
    }
    out
}

fn turn_of(page: &Page, r: &Rect) -> u8 {
    let mut votes = [0usize; 4];
    for c in &page.text.chars {
        if r.contains(c.rect.cx(), c.rect.cy()) {
            votes[c.turn as usize] += 1;
        }
    }
    match (0..4u8).max_by_key(|t| (votes[*t as usize], 4 - t)) {
        Some(t) if votes[t as usize] > 0 => t,
        _ if r.h() > 2.2 * r.w() => 3,
        _ => 0,
    }
}

/// Width of a label in Helvetica at size 1.
fn text_width(s: &str) -> f64 {
    s.bytes()
        .map(|b| {
            std14::WIN_ANSI[b as usize]
                .and_then(|g| {
                    std14::HELVETICA
                        .binary_search_by(|(k, _)| (*k).cmp(g))
                        .ok()
                })
                .map_or(0.6, |i| f64::from(std14::HELVETICA[i].1) / 1000.)
        })
        .sum()
}

fn overlay(pdf: &mut Pdf, page: &Page, list: &[Patch], content: &mut Vec<u8>, res: &mut Dictionary) {
    if list.is_empty() {
        return;
    }
    // Forms aren't repositioned by a page's leftover graphics state.
    let mut out = b"q\n".to_vec();
    out.append(content);
    out.extend(b"Q\n");
    let Some(m) = page.display.inverse() else {
        return;
    };
    // From here on: points as shown, y down.
    out.extend(
        format!(
            "q {} {} {} {} {} {} cm\n",
            num(m.a),
            num(m.b),
            num(m.c),
            num(m.d),
            num(m.e),
            num(m.f)
        )
        .bytes(),
    );
    let any_label = list.iter().any(|p| p.label.is_some());
    for p in list {
        let r = p.rect;
        // Labels sit on white; in stripe style everything is black.
        out.extend(
            format!(
                "{} g {} {} {} {} re f\n",
                if any_label { 1 } else { 0 },
                num(r.x0),
                num(r.y0),
                num(r.w()),
                num(r.h())
            )
            .bytes(),
        );
    }
    if any_label {
        let mut fonts = res
            .get(b"Font")
            .ok()
            .and_then(|o| font::dict_of(pdf, o))
            .cloned()
            .unwrap_or_default();
        fonts.set("RdLabel", helvetica());
        res.set("Font", fonts);
        for p in list {
            let Some(label) = &p.label else { continue };
            let r = p.rect;
            let upright = p.turn % 2 == 0;
            let (len, thick) = if upright { (r.w(), r.h()) } else { (r.h(), r.w()) };
            let w = text_width(label);
            let mut size = (thick * 0.78).clamp(2.5, 11.);
            let mut stretch = 100.;
            if w * size > len - 0.6 {
                size = ((len - 0.6) / w).max(size.min(3.5));
                if w * size > len - 0.6 {
                    stretch = ((len - 0.6) / (w * size) * 100.).max(10.);
                }
            }
            out.extend(format!("BT 0 g /RdLabel {} Tf {} Tz ", num(size), num(stretch)).bytes());
            let (dx, dy) = [(1., 0.), (0., 1.), (-1., 0.), (0., -1.)][p.turn as usize];
            let (ux, uy) = (dy, -dx);
            let (back, down) = (len / 2. - 0.3, size * 0.34);
            out.extend(
                format!(
                    "{} {} {} {} {} {} Tm ",
                    num(dx),
                    num(dy),
                    num(ux),
                    num(uy),
                    num(r.cx() - dx * back - ux * down),
                    num(r.cy() - dy * back - uy * down)
                )
                .bytes(),
            );
            write_str(label.as_bytes(), &mut out);
            out.extend(b" Tj ET\n");
        }
    }
    out.extend(b"Q\n");
    *content = out;
}

/// The page as one picture, with the redactions gone from it.
fn picture_page(
    pdf: &mut Pdf,
    doc: &Document,
    index: usize,
    page: &Page,
    list: &[Patch],
) -> Result<(Vec<u8>, Dictionary)> {
    let mut bmp = doc.doc.render(index, PICTURE_SCALE, 5000)?;
    let (sx, sy) = (
        f64::from(bmp.width) / page.size.0,
        f64::from(bmp.height) / page.size.1,
    );
    let w = bmp.width as usize;
    for p in list {
        let x0 = ((p.rect.x0 * sx).floor() - 1.).max(0.) as usize;
        let x1 = (((p.rect.x1 * sx).ceil() + 1.) as usize).min(w);
        let y0 = ((p.rect.y0 * sy).floor() - 1.).max(0.) as usize;
        let y1 = (((p.rect.y1 * sy).ceil() + 1.) as usize).min(bmp.height as usize);
        for y in y0..y1 {
            bmp.pixels[(y * w + x0) * 3..(y * w + x1) * 3].fill(255);
        }
    }
    let gray = bmp
        .pixels
        .chunks_exact(3)
        .all(|p| p[0].abs_diff(p[1]) < 3 && p[1].abs_diff(p[2]) < 3);
    let data: Vec<u8> = if gray {
        bmp.pixels.iter().step_by(3).copied().collect()
    } else {
        bmp.pixels.clone()
    };
    let mut d = dictionary! {
        "Type" => "XObject", "Subtype" => "Image",
        "Width" => i64::from(bmp.width), "Height" => i64::from(bmp.height),
        "BitsPerComponent" => 8,
        "ColorSpace" => if gray { "DeviceGray" } else { "DeviceRGB" },
    };
    let id = if gray {
        add_flate(pdf, d, data)?
    } else {
        let jpeg = encode_jpeg(&data, bmp.width as u16, bmp.height as u16, false)?;
        d.set("Filter", Object::Name(b"DCTDecode".to_vec()));
        pdf.add_object(Stream::new(d, jpeg).with_compression(false))
    };
    // As shown, whatever the page's rotation.
    let m = page
        .display
        .inverse()
        .ok_or_else(|| Error::Other("A page has no size.".into()))?;
    let content = format!(
        "q {} {} {} {} {} {} cm {} 0 0 {} 0 {} cm /RdPage Do Q\n",
        num(m.a),
        num(m.b),
        num(m.c),
        num(m.d),
        num(m.e),
        num(m.f),
        num(page.size.0),
        num(-page.size.1),
        num(page.size.1)
    );
    let mut x = Dictionary::new();
    x.set("RdPage", Object::Reference(id));
    Ok((content.into_bytes(), dictionary! { "XObject" => x }))
}

// MARK: - Checking

/// Reads the result as a stranger would and looks for anything left.
fn verify(
    job: &Job,
    bytes: &[u8],
    patches: &[Vec<Patch>],
    pdfium: &Pdfium,
    on_page: &mut dyn FnMut(usize),
) -> Result<(Vec<Problem>, Vec<String>)> {
    let mut problems = Vec::new();
    let mut texts = Vec::new();
    let doc = pdfium.open(bytes.to_vec())?;
    if doc.pages != patches.len() {
        return Err(Error::Other("The result has a different number of pages.".into()));
    }

    // Every way an accepted text can be written.
    let mut seen = std::collections::HashSet::new();
    let searchers: Vec<Searcher> = job
        .matches
        .iter()
        .filter(|m| m.state == State::Accepted && m.source != Source::Image)
        // Short ones ("5B") are part of other things everywhere.
        .filter(|m| {
            let n = key_of(&m.text).chars().count();
            m.kind != Kind::Area && (n >= SHORTEST || n >= 2 && m.source == Source::Term)
        })
        .filter(|m| seen.insert(key_of(&m.text)))
        // As written; variants were offered for review already.
        .filter_map(|m| Searcher::exact(&m.text, m.kind == Kind::Person))
        .collect();

    for (i, list) in patches.iter().enumerate() {
        on_page(i);
        let mut info = job.doc.pages[i].info.clone();
        info.problem = None;
        let display = display_matrix(&info.visible, info.rotate);
        // Pages that had pictures are read as pictures again.
        if !job.doc.pages[i].read && !job.pictures[i] {
            info.facts.images.clear();
            info.facts.curves = 0;
        } else {
            info.problem = Some(String::new());
        }
        let page = read_page(&doc, i, info)?;

        // Nothing but the labels inside the redactions.
        for p in list {
            let inner = p.rect.grow(-0.4, -0.4);
            let inside: String = page
                .raw
                .iter()
                .filter(|c| {
                    let r = display.map_rect(&c.rect);
                    inner.contains(r.cx(), r.cy())
                })
                .map(|c| c.ch.as_str())
                .collect::<String>()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            let allowed: Vec<&String> = list
                .iter()
                .filter(|o| o.rect.intersects(&p.rect))
                .filter_map(|o| o.label.as_ref())
                .collect();
            let mut rest = inside.clone();
            for l in &allowed {
                rest = rest.replacen(l.as_str(), "", 1);
            }
            // A neighbor's label reaching in, in part.
            let partial = allowed.iter().any(|l| l.contains(&rest));
            if !rest.is_empty() && !partial {
                problems.push(Problem {
                    page: i + 1,
                    what: "Text is still under a redaction.".into(),
                });
            }
        }

        // The accepted text nowhere else, unless it was kept on purpose.
        let kept: Vec<Rect> = job
            .matches
            .iter()
            .filter(|m| m.page == i && m.state == State::Rejected)
            .flat_map(|m| m.rects.clone())
            .collect();
        let replaced: Vec<Rect> = list.iter().map(|p| p.rect).collect();
        let mut hits: Vec<Finding> = Vec::new();
        for s in &searchers {
            s.find(&page.text, &mut hits);
        }
        for h in hits.iter().filter(|h| !h.unsure) {
            if covered(&h.rects, &kept) > 0.5 || covered(&h.rects, &replaced) > 0.5 {
                continue;
            }
            problems.push(Problem {
                page: i + 1,
                what: format!("“{}” is still on the page.", h.text),
            });
        }
        texts.push(page.text.reading().to_string());
    }

    // Nothing in the file besides pages.
    if let Some(what) = leftovers(bytes, job)? {
        problems.push(Problem { page: 0, what });
    }
    problems.dedup_by(|a, b| a.page == b.page && a.what == b.what);
    Ok((problems, texts))
}

/// Parts a redacted file must not have, and accepted text in any string.
fn leftovers(bytes: &[u8], job: &Job) -> Result<Option<String>> {
    const BAD: &[&[u8]] = &[
        b"Metadata", b"PieceInfo", b"Names", b"Outlines", b"AcroForm", b"Annots", b"OpenAction",
        b"AA", b"StructTreeRoot", b"OCProperties", b"EmbeddedFiles", b"JavaScript", b"JS",
        b"ActualText", b"Alt", b"Info", b"Thumb",
    ];
    let pdf = Pdf::load_mem(bytes)?;
    let needles: Vec<Vec<u8>> = job
        .matches
        .iter()
        .filter(|m| m.state == State::Accepted && m.kind != Kind::Area && m.source != Source::Image)
        .map(|m| m.text.clone())
        .filter(|t| t.len() >= 6)
        .flat_map(|t| {
            let wide: Vec<u8> = t.encode_utf16().flat_map(u16::to_be_bytes).collect();
            [t.into_bytes(), wide]
        })
        .collect();
    fn check(o: &Object, needles: &[Vec<u8>], depth: usize) -> Option<String> {
        if depth > 48 {
            return None;
        }
        match o {
            Object::Dictionary(d) => check_dict(d, needles, depth),
            Object::Stream(s) => check_dict(&s.dict, needles, depth),
            Object::Array(a) => a.iter().find_map(|x| check(x, needles, depth + 1)),
            Object::String(s, _) => needles
                .iter()
                .any(|n| s.windows(n.len()).any(|w| w == n.as_slice()))
                .then(|| "Accepted text is still inside the file.".to_string()),
            _ => None,
        }
    }
    fn check_dict(d: &Dictionary, needles: &[Vec<u8>], depth: usize) -> Option<String> {
        for (k, v) in d.iter() {
            // Resource names can be anything.
            if BAD.contains(&k.as_slice()) && !matches!(v, Object::Reference(_)) || *k == b"Annots" {
                return Some(format!(
                    "The file still has a “{}” part.",
                    String::from_utf8_lossy(k)
                ));
            }
            if let Some(p) = check(v, needles, depth + 1) {
                return Some(p);
            }
        }
        None
    }
    if pdf.trailer.has(b"Info") {
        return Ok(Some("The file still has document properties.".into()));
    }
    Ok(pdf
        .objects
        .values()
        .find_map(|o| check(o, &needles, 0)))
}
