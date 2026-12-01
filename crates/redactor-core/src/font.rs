//! Just enough about fonts to know where each letter is: how to split a
//! string into character codes and how far each one advances.

use std::collections::HashMap;

use lopdf::{Dictionary, Document, Object};

use crate::error::{Result, unsupported};
use crate::std14;

pub struct Font {
    kind: Kind,
}

enum Kind {
    Simple(Box<[f64; 256]>),
    Type0 {
        cmap: CMap,
        widths: HashMap<u32, f64>,
        default: f64,
    },
}

/// One character code in a string.
#[derive(Debug, Clone, Copy)]
pub struct Code {
    pub start: usize,
    pub len: usize,
    /// Advance in text space units for a font size of 1.
    pub width: f64,
    /// Word spacing applies (single-byte code 32).
    pub space: bool,
}

// MARK: - Loading

pub fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    let mut o = o;
    for _ in 0..16 {
        match o {
            Object::Reference(id) => match doc.objects.get(id) {
                Some(t) => o = t,
                None => return &Object::Null,
            },
            _ => return o,
        }
    }
    &Object::Null
}

pub fn get<'a>(doc: &'a Document, d: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    match deref(doc, d.get(key).ok()?) {
        Object::Null => None,
        o => Some(o),
    }
}

pub fn dict_of<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    match deref(doc, o) {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

pub fn number(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r as f64),
        _ => None,
    }
}

pub fn numbers(doc: &Document, o: &Object) -> Option<Vec<f64>> {
    match deref(doc, o) {
        Object::Array(a) => a.iter().map(|x| number(deref(doc, x))).collect(),
        _ => None,
    }
}

fn name_of<'a>(doc: &'a Document, d: &'a Dictionary, key: &[u8]) -> Option<&'a [u8]> {
    get(doc, d, key).and_then(|o| o.as_name().ok())
}

impl Font {
    pub fn load(doc: &Document, d: &Dictionary) -> Result<Font> {
        let kind = match name_of(doc, d, b"Subtype") {
            Some(b"Type0") => type0(doc, d)?,
            Some(b"Type3") => {
                let fm = d
                    .get(b"FontMatrix")
                    .ok()
                    .and_then(|o| numbers(doc, o))
                    .unwrap_or_else(|| vec![0.001, 0., 0., 0.001, 0., 0.]);
                let w = simple_widths(doc, d, fm.first().copied().unwrap_or(0.001), 0.);
                Kind::Simple(w)
            }
            _ => {
                if d.has(b"Widths") {
                    let missing = d
                        .get(b"FontDescriptor")
                        .ok()
                        .and_then(|o| dict_of(doc, o))
                        .and_then(|fd| get(doc, fd, b"MissingWidth"))
                        .and_then(number)
                        .unwrap_or(0.);
                    Kind::Simple(simple_widths(doc, d, 0.001, missing))
                } else {
                    Kind::Simple(standard_widths(doc, d)?)
                }
            }
        };
        Ok(Font { kind })
    }

    pub fn codes(&self, s: &[u8]) -> Vec<Code> {
        match &self.kind {
            Kind::Simple(w) => s
                .iter()
                .enumerate()
                .map(|(i, &b)| Code {
                    start: i,
                    len: 1,
                    width: w[b as usize],
                    space: b == 32,
                })
                .collect(),
            Kind::Type0 {
                cmap,
                widths,
                default,
            } => {
                let mut out = Vec::new();
                let mut i = 0;
                while i < s.len() {
                    let (len, cid) = cmap.next(&s[i..]);
                    out.push(Code {
                        start: i,
                        len,
                        width: widths.get(&cid).copied().unwrap_or(*default),
                        space: len == 1 && s[i] == 32,
                    });
                    i += len;
                }
                out
            }
        }
    }
}

fn simple_widths(doc: &Document, d: &Dictionary, scale: f64, missing: f64) -> Box<[f64; 256]> {
    let mut out = Box::new([missing * scale; 256]);
    let first = get(doc, d, b"FirstChar").and_then(number).unwrap_or(0.) as i64;
    if let Some(Object::Array(a)) = get(doc, d, b"Widths") {
        for (i, o) in a.iter().enumerate() {
            let code = first + i as i64;
            if let (0..=255, Some(w)) = (code, number(deref(doc, o))) {
                out[code as usize] = w * scale;
            }
        }
    }
    out
}

// MARK: - Standard fonts

fn standard_widths(doc: &Document, d: &Dictionary) -> Result<Box<[f64; 256]>> {
    let base = String::from_utf8_lossy(name_of(doc, d, b"BaseFont").unwrap_or(b"")).to_string();
    let n = base.to_lowercase().replace([' ', ','], "-");
    let n = n.split_once('+').map_or(n.as_str(), |(_, r)| r).to_string();
    let bold = n.contains("bold");
    let italic = n.contains("italic") || n.contains("oblique");
    if n.starts_with("courier") {
        return Ok(Box::new([0.6; 256]));
    }
    let (table, mut enc): (&[(&str, u16)], std14::Enc) =
        if n.starts_with("helvetica") || n.starts_with("arial") {
            let t = match (bold, italic) {
                (false, false) => std14::HELVETICA,
                (true, false) => std14::HELVETICA_BOLD,
                (false, true) => std14::HELVETICA_OBLIQUE,
                (true, true) => std14::HELVETICA_BOLDOBLIQUE,
            };
            (t, std14::STANDARD)
        } else if n.starts_with("times") {
            let t = match (bold, italic) {
                (false, false) => std14::TIMES_ROMAN,
                (true, false) => std14::TIMES_BOLD,
                (false, true) => std14::TIMES_ITALIC,
                (true, true) => std14::TIMES_BOLDITALIC,
            };
            (t, std14::STANDARD)
        } else if n.starts_with("symbol") {
            (std14::SYMBOL, std14::SYMBOL_ENC)
        } else if n.starts_with("zapfdingbats") {
            (std14::ZAPFDINGBATS, std14::ZAPF_ENC)
        } else {
            return unsupported(format!("the font “{base}”, which doesn't say how wide its letters are"));
        };
    let mut diffs: HashMap<u8, String> = HashMap::new();
    let named = |n: &[u8], enc: &mut std14::Enc| match n {
        b"WinAnsiEncoding" => *enc = std14::WIN_ANSI,
        b"MacRomanEncoding" => *enc = std14::MAC_ROMAN,
        b"StandardEncoding" => *enc = std14::STANDARD,
        _ => {}
    };
    match get(doc, d, b"Encoding") {
        Some(Object::Name(n)) => named(n, &mut enc),
        Some(Object::Dictionary(e)) => {
            if let Some(n) = name_of(doc, e, b"BaseEncoding") {
                named(n, &mut enc);
            }
            if let Some(Object::Array(a)) = get(doc, e, b"Differences") {
                let mut code = 0i64;
                for o in a {
                    match deref(doc, o) {
                        Object::Integer(i) => code = *i,
                        Object::Name(n) => {
                            if (0..256).contains(&code) {
                                diffs.insert(code as u8, String::from_utf8_lossy(n).into());
                            }
                            code += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        _ => {}
    }
    let mut out = Box::new([0.; 256]);
    for (i, w) in out.iter_mut().enumerate() {
        let g = diffs.get(&(i as u8)).map(String::as_str).or(enc[i]);
        *w = g
            .and_then(|g| table.binary_search_by(|(k, _)| (*k).cmp(g)).ok())
            .map_or(0.278, |j| table[j].1 as f64 / 1000.);
    }
    Ok(out)
}

// MARK: - Composite fonts

fn type0(doc: &Document, d: &Dictionary) -> Result<Kind> {
    let cmap = match get(doc, d, b"Encoding") {
        Some(Object::Name(n)) if n == b"Identity-H" => CMap::identity(),
        Some(Object::Name(n)) => {
            return unsupported(format!(
                "text in the encoding “{}”",
                String::from_utf8_lossy(n)
            ));
        }
        Some(Object::Stream(s)) => {
            if get(doc, &s.dict, b"WMode").and_then(number) == Some(1.) {
                return unsupported("vertical text");
            }
            let data = s
                .decompressed_content()
                .unwrap_or_else(|_| s.content.clone());
            CMap::parse(&data)?
        }
        _ => return unsupported("text without an encoding"),
    };
    let desc = match get(doc, d, b"DescendantFonts") {
        Some(Object::Array(a)) => a.first().and_then(|o| dict_of(doc, o)),
        _ => None,
    };
    let Some(desc) = desc else {
        return unsupported("an incomplete font");
    };
    let default = get(doc, desc, b"DW").and_then(number).unwrap_or(1000.) / 1000.;
    let mut widths = HashMap::new();
    if let Some(Object::Array(a)) = get(doc, desc, b"W") {
        let mut i = 0;
        while i + 1 < a.len() {
            let Some(first) = number(deref(doc, &a[i])) else {
                return unsupported("a font with damaged widths");
            };
            match deref(doc, &a[i + 1]) {
                Object::Array(ws) => {
                    for (k, w) in ws.iter().enumerate() {
                        if let Some(w) = number(deref(doc, w)) {
                            widths.insert(first as u32 + k as u32, w / 1000.);
                        }
                    }
                    i += 2;
                }
                last => {
                    let (Some(last), Some(w)) = (
                        number(last),
                        a.get(i + 2).and_then(|o| number(deref(doc, o))),
                    ) else {
                        return unsupported("a font with damaged widths");
                    };
                    for c in first as u32..=(last as u32).min(0xFFFF) {
                        widths.insert(c, w / 1000.);
                    }
                    i += 3;
                }
            }
        }
    }
    Ok(Kind::Type0 {
        cmap,
        widths,
        default,
    })
}

/// Character codes → CIDs.
struct CMap {
    /// (bytes, low, high)
    spaces: Vec<(usize, u32, u32)>,
    /// (low, high, first CID); `None` = identity
    ranges: Option<Vec<(u32, u32, u32)>>,
}

impl CMap {
    fn identity() -> Self {
        CMap {
            spaces: vec![(2, 0, 0xFFFF)],
            ranges: None,
        }
    }

    fn parse(data: &[u8]) -> Result<Self> {
        let text = String::from_utf8_lossy(data);
        let clean = text.replace('<', " <").replace('>', "> ");
        let toks: Vec<&str> = clean.split_whitespace().collect();
        let hex = |t: &str| -> Option<(usize, u32)> {
            let h = t.strip_prefix('<')?.strip_suffix('>')?;
            Some((h.len().div_ceil(2), u32::from_str_radix(h, 16).ok()?))
        };
        let mut spaces = Vec::new();
        let mut ranges = Vec::new();
        let mut identity = false;
        let mut i = 0;
        while i < toks.len() {
            match toks[i] {
                "usecmap" => {
                    if i > 0 && toks[i - 1] == "/Identity-H" {
                        identity = true;
                        spaces.push((2, 0, 0xFFFF));
                    } else {
                        return unsupported("text in an unusual encoding");
                    }
                }
                "begincodespacerange" => {
                    i += 1;
                    while i + 1 < toks.len() && toks[i] != "endcodespacerange" {
                        if let (Some((n, lo)), Some((_, hi))) = (hex(toks[i]), hex(toks[i + 1])) {
                            spaces.push((n, lo, hi));
                        }
                        i += 2;
                    }
                }
                "begincidrange" => {
                    i += 1;
                    while i + 2 < toks.len() && toks[i] != "endcidrange" {
                        if let (Some((_, lo)), Some((_, hi)), Ok(cid)) =
                            (hex(toks[i]), hex(toks[i + 1]), toks[i + 2].parse())
                        {
                            ranges.push((lo, hi, cid));
                        }
                        i += 3;
                    }
                }
                "begincidchar" => {
                    i += 1;
                    while i + 1 < toks.len() && toks[i] != "endcidchar" {
                        if let (Some((_, c)), Ok(cid)) = (hex(toks[i]), toks[i + 1].parse()) {
                            ranges.push((c, c, cid));
                        }
                        i += 2;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if spaces.is_empty() {
            return unsupported("text in an unusual encoding");
        }
        Ok(CMap {
            spaces,
            ranges: (!identity || !ranges.is_empty()).then_some(ranges),
        })
    }

    fn next(&self, s: &[u8]) -> (usize, u32) {
        let mut code = 0u32;
        for n in 1..=s.len().min(4) {
            code = code << 8 | s[n - 1] as u32;
            let fits = self.spaces.iter().any(|&(len, lo, hi)| {
                len == n
                    && (0..n).all(|k| {
                        let b = |v: u32| v >> (8 * k) & 0xFF;
                        b(code) >= b(lo) && b(code) <= b(hi)
                    })
            });
            if fits {
                return (n, self.cid(code));
            }
        }
        let shortest = self.spaces.iter().map(|s| s.0).min().unwrap_or(1);
        (shortest.clamp(1, s.len()), 0)
    }

    fn cid(&self, code: u32) -> u32 {
        match &self.ranges {
            None => code,
            Some(r) => r
                .iter()
                .find(|(lo, hi, _)| code >= *lo && code <= *hi)
                .map_or(0, |(lo, _, cid)| cid + (code - lo)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_font_widths() {
        let doc = Document::new();
        let mut d = Dictionary::new();
        d.set("Subtype", Object::Name(b"Type1".to_vec()));
        d.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
        d.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
        let f = Font::load(&doc, &d).unwrap();
        let c = f.codes(b"A 1");
        assert_eq!(c[0].width, 0.667);
        assert!(c[1].space && c[1].width == 0.278);
        assert_eq!(c[2].width, 0.556);
        d.set("BaseFont", Object::Name(b"Mystery".to_vec()));
        assert!(Font::load(&doc, &d).is_err());
    }

    #[test]
    fn cmaps() {
        let c = CMap::parse(b"1 begincodespacerange <00> <7F> endcodespacerange 1 begincodespacerange <8000> <FFFF> endcodespacerange 1 begincidrange <20><7E> 5 endcidrange").unwrap();
        assert_eq!(c.next(b"A"), (1, 5 + 0x21));
        assert_eq!(c.next(&[0x81, 0x02, 0x41]), (2, 0));
    }
}
