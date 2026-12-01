//! Rewrites a page's drawing instructions without the parts that must go.
//!
//! The rewriter follows the page as a PDF viewer would, works out where every
//! letter, picture and shape lands, and writes out only what stays:
//!
//! - **Letters** inside a redaction are dropped from their strings. The gap
//!   left behind is rounded, so it doesn't give away the exact width of what
//!   was there.
//! - **Pictures** lose their pixels there (see [`crate::image`]).
//! - **Shapes** inside a redaction are dropped (drawn letters, bar codes,
//!   signatures drawn as strokes); form lines that merely cross it stay.
//!
//! Everything invisible goes whether or not anything is redacted: hidden
//! layers, text outside the page, marked content (which can hold a copy of
//! the text, `/ActualText`), comments, and resources no longer used.
//!
//! Anything the rewriter can't follow with certainty is an error, never a
//! guess: the caller turns such pages into pictures or stops.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use crate::error::{Error, Result, unsupported};
use crate::font::{self, Font};
use crate::geom::{Matrix, Rect};
use crate::lexer::{Lexer, Op, Operand, write_name};

/// Rounds gaps to this many thousandths of the font size.
const GAP_STEP: f64 = 250.;
const MAX_DEPTH: usize = 12;

// MARK: - Interface

/// Removes pixels from pictures.
pub trait Eraser {
    /// A new image without the pixels inside `rects` (page space), given the
    /// matrix from the unit square to the page.
    fn erase(
        &mut self,
        doc: &mut Document,
        image: &Stream,
        to_page: &Matrix,
        rects: &[Rect],
    ) -> Result<ObjectId>;
}

/// What was found on the page while following it (page space).
#[derive(Debug, Clone, Default)]
pub struct PageFacts {
    pub images: Vec<Rect>,
    /// Vertical lines: x, bottom, top.
    pub vlines: Vec<(f64, f64, f64)>,
    pub curves: usize,
    pub letters: usize,
    pub letters_removed: usize,
}

pub struct Rewritten {
    pub content: Vec<u8>,
    pub resources: Dictionary,
    pub facts: PageFacts,
}

pub fn rewrite_page(
    doc: &mut Document,
    content: &[u8],
    resources: &Dictionary,
    visible: Rect,
    rects: &[Rect],
    hidden: &HashSet<ObjectId>,
    eraser: &mut dyn Eraser,
) -> Result<Rewritten> {
    let mut rw = Rewriter {
        doc,
        visible,
        rects,
        hidden,
        eraser,
        facts: PageFacts::default(),
        fonts: HashMap::new(),
        forms: HashMap::new(),
        checked_patterns: HashSet::new(),
    };
    let (content, resources) = rw.stream(content, resources, State::default(), 0)?;
    Ok(Rewritten {
        content,
        resources,
        facts: rw.facts,
    })
}

// MARK: - State

#[derive(Clone)]
struct State {
    ctm: Matrix,
    font: Option<Rc<Font>>,
    /// The font's name and object, to select it once a letter needs it: a
    /// font used only for removed text must not stay in the file.
    select: Option<(Vec<u8>, Object)>,
    selected: bool,
    size: f64,
    tc: f64,
    tw: f64,
    th: f64,
    tl: f64,
    rise: f64,
}

impl Default for State {
    fn default() -> Self {
        State {
            ctm: Matrix::ID,
            font: None,
            select: None,
            selected: false,
            size: 0.,
            tc: 0.,
            tw: 0.,
            th: 1.,
            tl: 0.,
            rise: 0.,
        }
    }
}

struct Rewriter<'a> {
    doc: &'a mut Document,
    visible: Rect,
    rects: &'a [Rect],
    hidden: &'a HashSet<ObjectId>,
    eraser: &'a mut dyn Eraser,
    facts: PageFacts,
    fonts: HashMap<ObjectId, Rc<Font>>,
    /// Rewritten forms, by source and result.
    forms: HashMap<String, ObjectId>,
    checked_patterns: HashSet<ObjectId>,
}

/// The stream being written.
struct Out {
    bytes: Vec<u8>,
    used: BTreeMap<&'static str, BTreeMap<Vec<u8>, Object>>,
    fresh: usize,
}

impl Out {
    /// Registers a resource and returns the name to use for it.
    fn resource(&mut self, cat: &'static str, name: &[u8], o: Object) -> Vec<u8> {
        let m = self.used.entry(cat).or_default();
        match m.get(name) {
            None => {
                m.insert(name.to_vec(), o);
                name.to_vec()
            }
            Some(have) if *have == o => name.to_vec(),
            Some(_) => {
                if let Some((n, _)) = m.iter().find(|(_, v)| **v == o) {
                    return n.clone();
                }
                loop {
                    let n = format!("Rd{}", self.fresh).into_bytes();
                    self.fresh += 1;
                    if !m.contains_key(&n) {
                        m.insert(n.clone(), o);
                        return n;
                    }
                }
            }
        }
    }
}

struct Subpath {
    ops: Vec<Op>,
    points: Vec<(f64, f64)>,
    segments: usize,
    curves: usize,
}

/// How many operands an instruction takes (the last ones count).
fn arity(op: &[u8]) -> Option<usize> {
    Some(match op {
        b"q" | b"Q" | b"h" | b"W" | b"W*" | b"n" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B"
        | b"B*" | b"b" | b"b*" | b"BT" | b"ET" | b"T*" => 0,
        b"w" | b"J" | b"j" | b"M" | b"i" | b"ri" | b"gs" | b"g" | b"G" | b"cs" | b"CS" | b"Tc"
        | b"Tw" | b"Tz" | b"TL" | b"Tr" | b"Ts" | b"Tj" | b"TJ" | b"'" | b"sh" | b"Do" => 1,
        b"d" | b"m" | b"l" | b"Td" | b"TD" | b"Tf" => 2,
        b"rg" | b"RG" | b"\"" => 3,
        b"k" | b"K" | b"v" | b"y" | b"re" => 4,
        b"cm" | b"c" | b"Tm" => 6,
        _ => return None,
    })
}

// MARK: - Streams

impl Rewriter<'_> {
    fn stream(
        &mut self,
        content: &[u8],
        resources: &Dictionary,
        initial: State,
        depth: usize,
    ) -> Result<(Vec<u8>, Dictionary)> {
        if depth > MAX_DEPTH {
            return unsupported("drawings nested too deeply");
        }
        let mut out = Out {
            bytes: Vec::with_capacity(content.len()),
            used: BTreeMap::new(),
            fresh: 0,
        };
        let mut st = initial;
        let mut stack: Vec<State> = Vec::new();
        let (mut tm, mut tlm) = (Matrix::ID, Matrix::ID);
        let mut in_text = false;
        // Advance of removed letters not yet made up for (text space).
        let mut pend: Option<f64> = None;
        let mut path: Vec<Subpath> = Vec::new();
        let mut clip: Option<Op> = None;
        // Marked content: whether each level is hidden.
        let mut marked: Vec<bool> = Vec::new();

        let mut lexer = Lexer::new(content);
        while let Some(mut op) = lexer.next_op()? {
            let hidden = marked.contains(&true);
            if let Some(n) = arity(&op.name) {
                if op.args.len() > n {
                    op.args.drain(..op.args.len() - n);
                }
                if op.args.len() < n {
                    return unsupported(format!(
                        "an incomplete “{}” instruction",
                        String::from_utf8_lossy(&op.name)
                    ));
                }
            }
            match op.name.as_slice() {
                // Graphics state
                b"q" => {
                    stack.push(st.clone());
                    op.write(&mut out.bytes);
                }
                b"Q" => {
                    if let Some(s) = stack.pop() {
                        st = s;
                        op.write(&mut out.bytes);
                    }
                }
                b"cm" => {
                    let m = matrix(&op)?;
                    st.ctm = m.then(&st.ctm);
                    op.write(&mut out.bytes);
                }
                b"w" | b"J" | b"j" | b"M" | b"i" | b"g" | b"G" | b"rg" | b"RG" | b"k" | b"K" => {
                    op.n(0)?;
                    op.args.retain(|a| a.num().is_some());
                    op.write(&mut out.bytes);
                }
                b"d" => {
                    if let Operand::Array(a) = &mut op.args[0] {
                        a.retain(|x| x.num().is_some());
                        op.write(&mut out.bytes);
                    }
                }
                b"ri" => op.write(&mut out.bytes),
                b"gs" => self.gs(&mut op, resources, &mut st, &mut out, depth)?,
                b"cs" | b"CS" => {
                    if let Some(n) = op.args[0].name().map(<[u8]>::to_vec) {
                        if let Some(o) = self.resource(resources, b"ColorSpace", &n) {
                            let new = out.resource("ColorSpace", &n, o);
                            op.args[0] = Operand::Name(new);
                        }
                        op.write(&mut out.bytes);
                    }
                }
                b"sc" | b"SC" | b"scn" | b"SCN" => {
                    op.args
                        .retain(|a| matches!(a, Operand::Num(_) | Operand::Name(_)));
                    if let Some(Operand::Name(n)) = op.args.last().cloned() {
                        match self.resource(resources, b"Pattern", &n) {
                            Some(o) => {
                                self.check_pattern(&o)?;
                                let new = out.resource("Pattern", &n, o);
                                *op.args.last_mut().unwrap() = Operand::Name(new);
                            }
                            None => continue,
                        }
                    }
                    op.write(&mut out.bytes);
                }
                b"sh" => {
                    if let Some(n) = op.args[0].name().map(<[u8]>::to_vec)
                        && !hidden
                        && let Some(o) = self.resource(resources, b"Shading", &n)
                    {
                        let new = out.resource("Shading", &n, o);
                        op.args[0] = Operand::Name(new);
                        op.write(&mut out.bytes);
                    }
                }

                // Paths
                b"m" | b"re" => {
                    for i in 0..op.args.len() {
                        op.n(i)?;
                    }
                    let mut s = Subpath {
                        ops: Vec::new(),
                        points: Vec::new(),
                        segments: 0,
                        curves: 0,
                    };
                    let (x, y) = (op.n(0)?, op.n(1)?);
                    s.points.push(st.ctm.apply(x, y));
                    if op.name == b"re" {
                        let (w, h) = (op.n(2)?, op.n(3)?);
                        s.points.push(st.ctm.apply(x + w, y));
                        s.points.push(st.ctm.apply(x + w, y + h));
                        s.points.push(st.ctm.apply(x, y + h));
                        s.segments = 4;
                    }
                    s.ops.push(op);
                    path.push(s);
                }
                b"l" | b"c" | b"v" | b"y" => {
                    let mut pts = Vec::new();
                    for i in (0..op.args.len()).step_by(2) {
                        pts.push(st.ctm.apply(op.n(i)?, op.n(i + 1)?));
                    }
                    // Drawing without a starting point shows nothing.
                    if let Some(s) = path.last_mut() {
                        s.points.extend(pts);
                        s.segments += 1;
                        s.curves += usize::from(op.name != b"l");
                        s.ops.push(op);
                    }
                }
                b"h" => {
                    if let Some(s) = path.last_mut() {
                        s.ops.push(op);
                    }
                }
                b"W" | b"W*" => clip = Some(op),
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" => {
                    self.paint(&op, std::mem::take(&mut path), clip.take(), hidden, &mut out);
                }

                // Text
                b"BT" => {
                    tm = Matrix::ID;
                    tlm = Matrix::ID;
                    pend = None;
                    if !in_text {
                        op.write(&mut out.bytes);
                    }
                    in_text = true;
                }
                b"ET" => {
                    pend = None;
                    if in_text {
                        op.write(&mut out.bytes);
                    }
                    in_text = false;
                }
                b"Tc" => {
                    st.tc = op.n(0)?;
                    op.write(&mut out.bytes);
                }
                b"Tw" => {
                    st.tw = op.n(0)?;
                    op.write(&mut out.bytes);
                }
                b"Tz" => {
                    st.th = op.n(0)? / 100.;
                    op.write(&mut out.bytes);
                }
                b"TL" => {
                    st.tl = op.n(0)?;
                    op.write(&mut out.bytes);
                }
                b"Ts" => {
                    st.rise = op.n(0)?;
                    op.write(&mut out.bytes);
                }
                b"Tr" => {
                    op.n(0)?;
                    op.write(&mut out.bytes);
                }
                b"Tf" => {
                    let Some(n) = op.args[0].name().map(<[u8]>::to_vec) else {
                        return unsupported("text with an unnamed font");
                    };
                    st.size = op.n(1)?;
                    match self.resource(resources, b"Font", &n) {
                        Some(o) => {
                            st.font = Some(self.font(&o)?);
                            st.select = Some((n, o));
                            st.selected = false;
                        }
                        None => st.font = None,
                    }
                }
                b"Td" | b"TD" => {
                    let (x, y) = (op.n(0)?, op.n(1)?);
                    if op.name == b"TD" {
                        st.tl = -y;
                    }
                    tlm = Matrix::new(1., 0., 0., 1., x, y).then(&tlm);
                    tm = tlm;
                    pend = None;
                    op.write(&mut out.bytes);
                }
                b"Tm" => {
                    tlm = matrix(&op)?;
                    tm = tlm;
                    pend = None;
                    op.write(&mut out.bytes);
                }
                b"T*" => {
                    tlm = Matrix::new(1., 0., 0., 1., 0., -st.tl).then(&tlm);
                    tm = tlm;
                    pend = None;
                    op.write(&mut out.bytes);
                }
                b"Tj" | b"TJ" | b"'" | b"\"" => {
                    if op.name == b"\"" {
                        st.tw = op.n(0)?;
                        st.tc = op.n(1)?;
                        for (v, name) in [(st.tw, "Tw"), (st.tc, "Tc")] {
                            out.bytes
                                .extend(format!("{} {name}\n", crate::lexer::num(v)).bytes());
                        }
                    }
                    if op.name == b"'" || op.name == b"\"" {
                        tlm = Matrix::new(1., 0., 0., 1., 0., -st.tl).then(&tlm);
                        tm = tlm;
                        pend = None;
                        out.bytes.extend(b"T*\n");
                    }
                    let items = match op.args.pop() {
                        Some(Operand::Array(a)) => a,
                        Some(s @ Operand::Str(_)) => vec![s],
                        _ => return unsupported("a damaged text instruction"),
                    };
                    self.show(&items, &mut st, &mut tm, &mut pend, hidden, &mut out)?;
                }

                // Pictures and forms
                b"Do" => {
                    if let Some(n) = op.args[0].name().map(<[u8]>::to_vec)
                        && !hidden
                        && let Some(o) = self.resource(resources, b"XObject", &n)
                        && let Some(new) = self.xobject(&o, resources, &st, depth)?
                    {
                        let new = out.resource("XObject", &n, new);
                        write_name(&new, &mut out.bytes);
                        out.bytes.extend(b" Do\n");
                    }
                }
                b"BI" => {
                    if !hidden {
                        self.inline_image(op, resources, &st, &mut out)?;
                    }
                }

                // Marked content is dropped, but hidden layers count.
                b"BMC" => marked.push(false),
                b"BDC" => {
                    let hide = op.args.first().and_then(Operand::name) == Some(b"OC")
                        && op
                            .args
                            .get(1)
                            .and_then(Operand::name)
                            .and_then(|n| self.resource(resources, b"Properties", n))
                            .is_some_and(|o| self.is_hidden(&o));
                    marked.push(hide);
                }
                b"EMC" => {
                    marked.pop();
                }
                // Type 3 glyph metrics, compatibility sections, anything
                // unknown: nothing to draw.
                _ => {}
            }
        }
        if in_text {
            out.bytes.extend(b"ET\n");
        }
        for _ in stack {
            out.bytes.extend(b"Q\n");
        }

        // Only what is still used.
        let mut res = Dictionary::new();
        for (cat, m) in out.used {
            let mut d = Dictionary::new();
            for (n, o) in m {
                d.set(n, o);
            }
            res.set(cat, d);
        }
        for n in [&b"DefaultGray"[..], b"DefaultRGB", b"DefaultCMYK"] {
            if let Some(o) = self.resource(resources, b"ColorSpace", n) {
                let mut d = match res.get(b"ColorSpace") {
                    Ok(Object::Dictionary(d)) => d.clone(),
                    _ => Dictionary::new(),
                };
                d.set(n, o);
                res.set("ColorSpace", d);
            }
        }
        Ok((out.bytes, res))
    }

    // MARK: - Resources

    fn resource(&self, res: &Dictionary, cat: &[u8], name: &[u8]) -> Option<Object> {
        let d = font::dict_of(self.doc, res.get(cat).ok()?)?;
        let o = d.get(name).ok()?;
        // Keep the last reference in a chain, so objects stay shared.
        match o {
            Object::Reference(id) => self.doc.objects.contains_key(id).then(|| o.clone()),
            _ => Some(o.clone()),
        }
    }

    fn font(&mut self, o: &Object) -> Result<Rc<Font>> {
        if let Object::Reference(id) = o
            && let Some(f) = self.fonts.get(id)
        {
            return Ok(f.clone());
        }
        let Some(d) = font::dict_of(self.doc, o) else {
            return unsupported("a missing font");
        };
        // Letters drawn with other text inside them can't be followed.
        if let Some(Object::Dictionary(procs)) = font::get(self.doc, d, b"CharProcs") {
            for (_, p) in procs.iter() {
                if let Object::Stream(s) = font::deref(self.doc, p)
                    && draws_text_or(&stream_bytes(s)?, &[])?
                {
                    return unsupported("a font whose letters contain text");
                }
            }
        }
        let f = Rc::new(Font::load(self.doc, d)?);
        if let Object::Reference(id) = o {
            self.fonts.insert(*id, f.clone());
        }
        Ok(f)
    }

    fn check_pattern(&mut self, o: &Object) -> Result<()> {
        if let Object::Reference(id) = o
            && !self.checked_patterns.insert(*id)
        {
            return Ok(());
        }
        if let Object::Stream(s) = font::deref(self.doc, o)
            && draws_text_or(&stream_bytes(s)?, &[b"Do", b"BI"])?
        {
            return unsupported("a fill pattern that contains text or pictures");
        }
        Ok(())
    }

    fn is_hidden(&self, o: &Object) -> bool {
        if let Object::Reference(id) = o
            && self.hidden.contains(id)
        {
            return true;
        }
        let Some(d) = font::dict_of(self.doc, o) else {
            return false;
        };
        if d.get(b"Type").ok().and_then(|t| t.as_name().ok()) != Some(b"OCMD") {
            return false;
        }
        let groups: Vec<ObjectId> = match d.get(b"OCGs") {
            Ok(Object::Reference(id)) => match self.doc.objects.get(id) {
                Some(Object::Array(a)) => a.iter().filter_map(|x| x.as_reference().ok()).collect(),
                _ => vec![*id],
            },
            Ok(Object::Array(a)) => a.iter().filter_map(|x| x.as_reference().ok()).collect(),
            _ => return false,
        };
        if groups.is_empty() {
            return false;
        }
        let off = |id: &ObjectId| self.hidden.contains(id);
        let visible = match d.get(b"P").ok().and_then(|p| p.as_name().ok()) {
            Some(b"AllOn") => !groups.iter().any(off),
            Some(b"AnyOff") => groups.iter().any(off),
            Some(b"AllOff") => groups.iter().all(off),
            _ => !groups.iter().all(off),
        };
        !visible
    }

    fn gs(
        &mut self,
        op: &mut Op,
        resources: &Dictionary,
        st: &mut State,
        out: &mut Out,
        depth: usize,
    ) -> Result<()> {
        let Some(name) = op.args[0].name().map(<[u8]>::to_vec) else {
            return Ok(());
        };
        let Some(o) = self.resource(resources, b"ExtGState", &name) else {
            return Ok(());
        };
        let Some(mut d) = font::dict_of(self.doc, &o).cloned() else {
            return Ok(());
        };
        if let Ok(f) = d.get(b"Font")
            && let Object::Array(a) = font::deref(self.doc, f).clone()
            && a.len() == 2
        {
            st.font = Some(self.font(&a[0])?);
            st.size = font::number(font::deref(self.doc, &a[1])).unwrap_or(0.);
            st.select = None;
            st.selected = true;
        }
        // A soft mask is a drawing of its own.
        let mask = d.get(b"SMask").ok().and_then(|m| {
            match font::deref(self.doc, m) {
                Object::Dictionary(m) => Some(m.clone()),
                _ => None,
            }
        });
        let mut new = o;
        if let Some(mut m) = mask {
            let group = m.get(b"G").ok().cloned().unwrap_or(Object::Null);
            match self.xobject(&group, resources, st, depth)? {
                Some(g) => {
                    m.set("G", g);
                    d.set("SMask", m);
                }
                None => return unsupported("a transparency mask that is hidden"),
            }
            new = Object::Dictionary(d);
        }
        let n = out.resource("ExtGState", &name, new);
        op.args[0] = Operand::Name(n);
        op.write(&mut out.bytes);
        Ok(())
    }

    // MARK: - Shapes

    fn paint(&mut self, op: &Op, path: Vec<Subpath>, clip: Option<Op>, hidden: bool, out: &mut Out) {
        let write = |subs: &mut dyn Iterator<Item = &Subpath>, bytes: &mut Vec<u8>| {
            let mut any = false;
            for s in subs {
                any = true;
                for o in &s.ops {
                    o.write(bytes);
                }
            }
            any
        };
        let paints = op.name != b"n" && !hidden;
        let keep: Vec<bool> = path.iter().map(|s| paints && self.keep_shape(s)).collect();
        if paints {
            for (s, _) in path.iter().zip(&keep).filter(|(_, k)| **k) {
                self.note_shape(s);
            }
        }
        let all = keep.iter().all(|k| *k);
        if paints && all {
            write(&mut path.iter(), &mut out.bytes);
            if let Some(c) = &clip {
                c.write(&mut out.bytes);
            }
            op.write(&mut out.bytes);
            return;
        }
        if paints {
            let mut kept = path.iter().zip(&keep).filter(|(_, k)| **k).map(|(s, _)| s);
            if write(&mut kept, &mut out.bytes) {
                op.write(&mut out.bytes);
            }
        }
        // The clipping path still applies to what follows.
        if let Some(c) = clip {
            if write(&mut path.iter(), &mut out.bytes) {
                c.write(&mut out.bytes);
                out.bytes.extend(b"n\n");
            }
        }
    }

    fn keep_shape(&self, s: &Subpath) -> bool {
        if s.points.is_empty() {
            return true;
        }
        let b = Rect::around(s.points.iter().copied());
        if !b.is_finite() {
            return false;
        }
        !self.rects.iter().any(|r| {
            r.grow(1.5, 1.5).contains_rect(&b)
                // Handwriting or a logo that reaches out of the redaction.
                || (s.segments > 8 && s.curves > 0 && b.grow(0.1, 0.1).intersects(r))
        })
    }

    fn note_shape(&mut self, s: &Subpath) {
        self.facts.curves += s.curves;
        if s.points.is_empty() {
            return;
        }
        let b = Rect::around(s.points.iter().copied());
        if b.h() > 5. {
            if b.w() < 1.5 {
                self.facts.vlines.push((b.cx(), b.y0, b.y1));
            } else if s.segments <= 5 && s.curves == 0 {
                self.facts.vlines.push((b.x0, b.y0, b.y1));
                self.facts.vlines.push((b.x1, b.y0, b.y1));
            }
        }
    }

    // MARK: - Text

    fn show(
        &mut self,
        items: &[Operand],
        st: &mut State,
        tm: &mut Matrix,
        pend: &mut Option<f64>,
        hidden: bool,
        stream: &mut Out,
    ) -> Result<()> {
        let Some(font) = st.font.clone() else {
            // Viewers substitute a font here; where letters land is a guess.
            return unsupported("text without a font");
        };
        enum Piece {
            Text(Vec<u8>),
            Adjust(f64),
        }
        let scale = st.size * st.th;
        let mut pieces: Vec<Piece> = Vec::new();
        let mut gap = pend.take();
        // A spacing number that belongs to the text only if a letter follows.
        let mut spacing: Option<f64> = None;
        let mut changed = gap.is_some();
        let quantize = |tx: f64| {
            if scale.abs() < 1e-9 {
                0.
            } else {
                (-tx / scale * 1000. / GAP_STEP).round() * GAP_STEP
            }
        };
        for item in items {
            match item {
                Operand::Num(n) => {
                    let tx = -n / 1000. * scale;
                    *tm = Matrix::new(1., 0., 0., 1., tx, 0.).then(tm);
                    match &mut gap {
                        Some(g) => *g += tx,
                        None => *spacing.get_or_insert(0.) += n,
                    }
                }
                Operand::Str(s) => {
                    for c in font.codes(s) {
                        let w = c.width * st.size * st.th;
                        let tx = (c.width * st.size
                            + st.tc
                            + if c.space { st.tw } else { 0. })
                            * st.th;
                        self.facts.letters += 1;
                        let gone = hidden || self.letter_goes(w, st, tm);
                        *tm = Matrix::new(1., 0., 0., 1., tx, 0.).then(tm);
                        if gone {
                            self.facts.letters_removed += 1;
                            changed = true;
                            let before = spacing.take().map_or(0., |n| -n / 1000. * scale);
                            *gap.get_or_insert(0.) += before + tx;
                            continue;
                        }
                        if let Some(g) = gap.take() {
                            pieces.push(Piece::Adjust(quantize(g)));
                        }
                        if let Some(n) = spacing.take() {
                            pieces.push(Piece::Adjust(n));
                        }
                        let bytes = &s[c.start..c.start + c.len];
                        match pieces.last_mut() {
                            Some(Piece::Text(t)) => t.extend(bytes),
                            _ => pieces.push(Piece::Text(bytes.to_vec())),
                        }
                    }
                }
                _ => {}
            }
        }
        // Spacing after the last letter still moves what follows.
        if let Some(n) = spacing {
            pieces.push(Piece::Adjust(n));
        }
        *pend = gap;
        if !changed || pieces.iter().any(|p| matches!(p, Piece::Text(_) | Piece::Adjust(_))) {
            if pieces.is_empty() {
                return Ok(());
            }
            if !st.selected
                && let Some((n, o)) = st.select.clone()
            {
                let name = stream.resource("Font", &n, o);
                write_name(&name, &mut stream.bytes);
                stream
                    .bytes
                    .extend(format!(" {} Tf\n", crate::lexer::num(st.size)).bytes());
                st.selected = true;
            }
            let out = &mut stream.bytes;
            out.push(b'[');
            for p in &pieces {
                match p {
                    Piece::Text(t) => crate::lexer::write_str(t, out),
                    Piece::Adjust(n) => {
                        out.extend(crate::lexer::num(*n).bytes());
                        out.push(b' ');
                    }
                }
            }
            out.extend(b"] TJ\n");
        }
        Ok(())
    }

    /// Whether the letter at `tm` is inside a redaction or off the page.
    fn letter_goes(&self, w: f64, st: &State, tm: &Matrix) -> bool {
        let m = tm.then(&st.ctm);
        let mut on_page = false;
        for px in [0.25, 0.5, 0.75] {
            for py in [0.15, 0.5] {
                let (x, y) = m.apply(px * w, py * st.size + st.rise);
                if !x.is_finite() || !y.is_finite() {
                    return true;
                }
                if self.rects.iter().any(|r| r.contains(x, y)) {
                    return true;
                }
                on_page |= self.visible.contains(x, y);
            }
        }
        !on_page
    }

    // MARK: - Pictures and forms

    /// The XObject to use instead, or `None` if it goes.
    fn xobject(
        &mut self,
        o: &Object,
        parent: &Dictionary,
        st: &State,
        depth: usize,
    ) -> Result<Option<Object>> {
        let Object::Stream(s) = font::deref(self.doc, o) else {
            return Ok(None);
        };
        if s.dict.get(b"OC").is_ok_and(|oc| self.is_hidden(oc)) {
            return Ok(None);
        }
        match s.dict.get(b"Subtype").ok().and_then(|n| n.as_name().ok()) {
            Some(b"Image") => {
                let b = st.ctm.map_rect(&Rect::new(0., 0., 1., 1.));
                if !b.is_finite() || !b.grow(0.01, 0.01).intersects(&self.visible) {
                    return Ok(None);
                }
                self.facts.images.push(b);
                let hits: Vec<Rect> = self
                    .rects
                    .iter()
                    .filter(|r| r.intersects(&b.grow(0.01, 0.01)))
                    .copied()
                    .collect();
                if hits.is_empty() {
                    return Ok(Some(o.clone()));
                }
                if hits.iter().any(|r| r.contains_rect(&b)) {
                    return Ok(None);
                }
                let s = s.clone();
                let id = self.eraser.erase(self.doc, &s, &st.ctm, &hits)?;
                Ok(Some(Object::Reference(id)))
            }
            Some(b"Form") => {
                let s = s.clone();
                let bytes = stream_bytes(&s)?;
                let m = s
                    .dict
                    .get(b"Matrix")
                    .ok()
                    .and_then(|m| font::numbers(self.doc, m))
                    .filter(|m| m.len() == 6)
                    .map_or(Matrix::ID, |m| Matrix::new(m[0], m[1], m[2], m[3], m[4], m[5]));
                let res = s
                    .dict
                    .get(b"Resources")
                    .ok()
                    .and_then(|r| font::dict_of(self.doc, r))
                    .unwrap_or(parent)
                    .clone();
                let mut inner = st.clone();
                inner.ctm = m.then(&st.ctm);
                inner.selected = false;
                let (content, res) = self.stream(&bytes, &res, inner, depth + 1)?;
                let mut d = Dictionary::new();
                d.set("Type", Object::Name(b"XObject".to_vec()));
                d.set("Subtype", Object::Name(b"Form".to_vec()));
                for k in [&b"BBox"[..], b"Matrix", b"Group"] {
                    if let Ok(v) = s.dict.get(k) {
                        d.set(k, v.clone());
                    }
                }
                d.set("Resources", res);
                let key = format!("{d:?}{content:?}");
                if let Some(id) = self.forms.get(&key) {
                    return Ok(Some(Object::Reference(*id)));
                }
                let id = self.doc.add_object(Stream::new(d, content));
                self.forms.insert(key, id);
                Ok(Some(Object::Reference(id)))
            }
            _ => Ok(None),
        }
    }

    fn inline_image(
        &mut self,
        op: Op,
        resources: &Dictionary,
        st: &State,
        out: &mut Out,
    ) -> Result<()> {
        // As an ordinary image, so there is one way to erase pixels.
        let Some(Operand::Dict(entries)) = op.args.first() else {
            return Ok(());
        };
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"XObject".to_vec()));
        d.set("Subtype", Object::Name(b"Image".to_vec()));
        for (k, v) in entries {
            let key: &[u8] = match k.as_slice() {
                b"W" => b"Width",
                b"H" => b"Height",
                b"BPC" => b"BitsPerComponent",
                b"CS" => b"ColorSpace",
                b"F" => b"Filter",
                b"DP" => b"DecodeParms",
                b"IM" => b"ImageMask",
                b"D" => b"Decode",
                b"I" => b"Interpolate",
                b"Width" | b"Height" | b"BitsPerComponent" | b"ColorSpace" | b"Filter"
                | b"DecodeParms" | b"ImageMask" | b"Decode" | b"Interpolate" => k,
                _ => continue,
            };
            let value = if key == b"ColorSpace" || key == b"Filter" {
                expand(v)
            } else {
                to_object(v)
            };
            let value = match (key, &value) {
                (b"ColorSpace", Object::Name(n)) => self
                    .resource(resources, b"ColorSpace", n)
                    .unwrap_or(value.clone()),
                _ => value,
            };
            d.set(key, value);
        }
        let id = self.doc.add_object(Stream::new(d, op.data));
        if let Some(o) = self.xobject(&Object::Reference(id), resources, st, 0)? {
            let n = out.resource("XObject", b"RdInline", o);
            write_name(&n, &mut out.bytes);
            out.bytes.extend(b" Do\n");
        }
        Ok(())
    }
}

// MARK: - Helpers

fn matrix(op: &Op) -> Result<Matrix> {
    Ok(Matrix::new(
        op.n(0)?,
        op.n(1)?,
        op.n(2)?,
        op.n(3)?,
        op.n(4)?,
        op.n(5)?,
    ))
}

pub fn stream_bytes(s: &Stream) -> Result<Vec<u8>> {
    if s.dict.get(b"Filter").is_err() {
        return Ok(s.content.clone());
    }
    s.decompressed_content()
        .map_err(|e| Error::Unsupported(format!("content that can't be unpacked ({e})")))
}

/// Whether a drawing shows text or uses one of `also`.
fn draws_text_or(content: &[u8], also: &[&[u8]]) -> Result<bool> {
    let mut l = Lexer::new(content);
    while let Some(op) = l.next_op()? {
        let n = op.name.as_slice();
        if matches!(n, b"Tj" | b"TJ" | b"'" | b"\"") || also.contains(&n) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn to_object(o: &Operand) -> Object {
    match o {
        Operand::Num(n) if *n == n.trunc() => Object::Integer(*n as i64),
        Operand::Num(n) => Object::Real(*n as f32),
        Operand::Str(s) => Object::String(s.clone(), lopdf::StringFormat::Hexadecimal),
        Operand::Name(n) => Object::Name(n.clone()),
        Operand::Array(a) => Object::Array(a.iter().map(to_object).collect()),
        Operand::Dict(d) => {
            let mut out = Dictionary::new();
            for (k, v) in d {
                out.set(k.clone(), to_object(v));
            }
            Object::Dictionary(out)
        }
        Operand::Word(w) => match w.as_slice() {
            b"true" => Object::Boolean(true),
            b"false" => Object::Boolean(false),
            _ => Object::Null,
        },
    }
}

/// Inline images' short names for color spaces and filters.
fn expand(o: &Operand) -> Object {
    match o {
        Operand::Name(n) => Object::Name(match n.as_slice() {
            b"G" => b"DeviceGray".to_vec(),
            b"RGB" => b"DeviceRGB".to_vec(),
            b"CMYK" => b"DeviceCMYK".to_vec(),
            b"I" => b"Indexed".to_vec(),
            b"AHx" => b"ASCIIHexDecode".to_vec(),
            b"A85" => b"ASCII85Decode".to_vec(),
            b"LZW" => b"LZWDecode".to_vec(),
            b"Fl" => b"FlateDecode".to_vec(),
            b"RL" => b"RunLengthDecode".to_vec(),
            b"CCF" => b"CCITTFaxDecode".to_vec(),
            b"DCT" => b"DCTDecode".to_vec(),
            _ => n.clone(),
        }),
        Operand::Array(a) => Object::Array(a.iter().map(expand).collect()),
        _ => to_object(o),
    }
}
