//! Splits a content stream into operators and operands.

use crate::error::{Result, unsupported};

#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    Num(f64),
    Str(Vec<u8>),
    Name(Vec<u8>),
    Array(Vec<Operand>),
    Dict(Vec<(Vec<u8>, Operand)>),
    /// `true`, `false`, `null`
    Word(Vec<u8>),
}

impl Operand {
    pub fn num(&self) -> Option<f64> {
        match self {
            Operand::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn name(&self) -> Option<&[u8]> {
        match self {
            Operand::Name(n) => Some(n),
            _ => None,
        }
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        match self {
            Operand::Num(n) => out.extend(num(*n).bytes()),
            Operand::Str(s) => write_str(s, out),
            Operand::Name(n) => write_name(n, out),
            Operand::Word(w) => out.extend(w),
            Operand::Array(a) => {
                out.push(b'[');
                for (i, o) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(b' ');
                    }
                    o.write(out);
                }
                out.push(b']');
            }
            Operand::Dict(d) => {
                out.extend(b"<<");
                for (k, v) in d {
                    write_name(k, out);
                    out.push(b' ');
                    v.write(out);
                    out.push(b' ');
                }
                out.extend(b">>");
            }
        }
    }
}

/// A number as PDF wants it (no exponents).
pub fn num(n: f64) -> String {
    if n == n.trunc() && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    let s = format!("{n:.5}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn write_str(s: &[u8], out: &mut Vec<u8>) {
    out.push(b'<');
    for b in s {
        out.extend(format!("{b:02X}").bytes());
    }
    out.push(b'>');
}

pub fn write_name(n: &[u8], out: &mut Vec<u8>) {
    out.push(b'/');
    for &b in n {
        if b.is_ascii_alphanumeric() || b"_-.+*:,'\"@!$&=;?^`~|".contains(&b) {
            out.push(b);
        } else {
            out.extend(format!("#{b:02X}").bytes());
        }
    }
}

#[derive(Debug, Clone)]
pub struct Op {
    pub name: Vec<u8>,
    pub args: Vec<Operand>,
    /// Inline image data (`BI` only; its dictionary is `args[0]`).
    pub data: Vec<u8>,
}

impl Op {
    pub fn n(&self, i: usize) -> Result<f64> {
        match self.args.get(i).and_then(Operand::num) {
            Some(n) if n.is_finite() => Ok(n),
            _ => unsupported(format!(
                "a malformed “{}” instruction",
                String::from_utf8_lossy(&self.name)
            )),
        }
    }
    pub fn write(&self, out: &mut Vec<u8>) {
        for a in &self.args {
            a.write(out);
            out.push(b' ');
        }
        out.extend(&self.name);
        out.push(b'\n');
    }
}

pub struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
}

fn is_ws(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}
fn is_delim(b: u8) -> bool {
    b"()<>[]{}/%".contains(&b)
}

impl<'a> Lexer<'a> {
    pub fn new(s: &'a [u8]) -> Self {
        Self { s, i: 0 }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.s.get(self.i) {
            if is_ws(b) {
                self.i += 1;
            } else if b == b'%' {
                while self.i < self.s.len() && !matches!(self.s[self.i], 10 | 13) {
                    self.i += 1;
                }
            } else {
                break;
            }
        }
    }

    fn word(&mut self) -> &'a [u8] {
        let start = self.i;
        while self
            .s
            .get(self.i)
            .is_some_and(|&b| !is_ws(b) && !is_delim(b))
        {
            self.i += 1;
        }
        &self.s[start..self.i]
    }

    /// The next operator with its operands, or `None` at the end.
    pub fn next_op(&mut self) -> Result<Option<Op>> {
        let mut args = Vec::new();
        loop {
            self.skip_ws();
            let Some(&b) = self.s.get(self.i) else {
                return Ok(None);
            };
            if let Some(o) = self.operand(0)? {
                args.push(o);
                // Operands pile up only in damaged streams.
                if args.len() > 4096 {
                    return unsupported("a damaged page description");
                }
                continue;
            }
            let w = self.word();
            if w.is_empty() {
                // A stray delimiter: skipping it could hide text.
                return unsupported(format!("a stray “{}” in the page", b as char));
            }
            if w == b"BI" {
                return self.inline_image().map(Some);
            }
            return Ok(Some(Op {
                name: w.to_vec(),
                args,
                data: Vec::new(),
            }));
        }
    }

    /// An operand, or `None` if an operator starts here.
    fn operand(&mut self, depth: usize) -> Result<Option<Operand>> {
        if depth > 32 {
            return unsupported("a page description nested too deeply");
        }
        self.skip_ws();
        let Some(&b) = self.s.get(self.i) else {
            return Ok(None);
        };
        Ok(Some(match b {
            b'/' => {
                self.i += 1;
                Operand::Name(decode_name(self.word()))
            }
            b'(' => Operand::Str(self.literal()?),
            b'<' if self.s.get(self.i + 1) == Some(&b'<') => {
                self.i += 2;
                Operand::Dict(self.dict(b">>", depth)?)
            }
            b'<' => Operand::Str(self.hex()?),
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                loop {
                    self.skip_ws();
                    match self.s.get(self.i) {
                        None => return unsupported("an unfinished list in the page"),
                        Some(b']') => {
                            self.i += 1;
                            break;
                        }
                        _ => match self.operand(depth + 1)? {
                            Some(o) => v.push(o),
                            None => return unsupported("a damaged list in the page"),
                        },
                    }
                }
                Operand::Array(v)
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => {
                let w = self.word();
                Operand::Num(parse_num(w))
            }
            _ => {
                let save = self.i;
                let w = self.word();
                if matches!(w, b"true" | b"false" | b"null") {
                    Operand::Word(w.to_vec())
                } else {
                    self.i = save;
                    return Ok(None);
                }
            }
        }))
    }

    fn dict(&mut self, end: &[u8], depth: usize) -> Result<Vec<(Vec<u8>, Operand)>> {
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            if self.s[self.i.min(self.s.len())..].starts_with(end) {
                self.i += end.len();
                return Ok(out);
            }
            let Some(Operand::Name(k)) = self.operand(depth + 1)? else {
                return unsupported("a damaged dictionary in the page");
            };
            let Some(v) = self.operand(depth + 1)? else {
                return unsupported("a damaged dictionary in the page");
            };
            out.push((k, v));
        }
    }

    fn literal(&mut self) -> Result<Vec<u8>> {
        self.i += 1;
        let mut depth = 1;
        let mut out = Vec::new();
        while let Some(&b) = self.s.get(self.i) {
            self.i += 1;
            match b {
                b'(' => {
                    depth += 1;
                    out.push(b);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(out);
                    }
                    out.push(b);
                }
                b'\\' => {
                    let Some(&c) = self.s.get(self.i) else { break };
                    self.i += 1;
                    match c {
                        b'n' => out.push(10),
                        b'r' => out.push(13),
                        b't' => out.push(9),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut v = (c - b'0') as u32;
                            for _ in 0..2 {
                                match self.s.get(self.i) {
                                    Some(d @ b'0'..=b'7') => {
                                        v = v * 8 + (d - b'0') as u32;
                                        self.i += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(v as u8);
                        }
                        b'\r' => {
                            if self.s.get(self.i) == Some(&b'\n') {
                                self.i += 1;
                            }
                        }
                        b'\n' => {}
                        _ => out.push(c),
                    }
                }
                b'\r' => {
                    if self.s.get(self.i) == Some(&b'\n') {
                        self.i += 1;
                    }
                    out.push(10);
                }
                _ => out.push(b),
            }
        }
        unsupported("unfinished text in the page")
    }

    fn hex(&mut self) -> Result<Vec<u8>> {
        self.i += 1;
        let mut digits = Vec::new();
        while let Some(&b) = self.s.get(self.i) {
            self.i += 1;
            match b {
                b'>' => {
                    if digits.len() % 2 == 1 {
                        digits.push(0);
                    }
                    return Ok(digits.chunks(2).map(|p| p[0] << 4 | p[1]).collect());
                }
                _ => {
                    if let Some(d) = (b as char).to_digit(16) {
                        digits.push(d as u8);
                    }
                }
            }
        }
        unsupported("unfinished text in the page")
    }

    fn inline_image(&mut self) -> Result<Op> {
        let dict = self.dict(b"ID", 0)?;
        // One white-space byte follows ID.
        if self.s.get(self.i) == Some(&b'\r') && self.s.get(self.i + 1) == Some(&b'\n') {
            self.i += 2;
        } else {
            self.i += 1;
        }
        let start = self.i;
        let get = |long: &[u8], short: &[u8]| {
            dict.iter()
                .find(|(k, _)| k == long || k == short)
                .map(|(_, v)| v)
        };
        // Uncompressed images have a known length.
        let mut from = start;
        if get(b"Filter", b"F").is_none() {
            let int = |l: &[u8], s: &[u8]| get(l, s).and_then(Operand::num).unwrap_or(0.) as usize;
            let mask = get(b"ImageMask", b"IM") == Some(&Operand::Word(b"true".to_vec()));
            let bpc = if mask { 1 } else { int(b"BitsPerComponent", b"BPC") };
            let comps = match get(b"ColorSpace", b"CS").and_then(Operand::name) {
                Some(b"DeviceRGB" | b"RGB") => 3,
                Some(b"DeviceCMYK" | b"CMYK") => 4,
                _ => 1,
            };
            let row = (int(b"Width", b"W") * comps * bpc).div_ceil(8);
            from = start.saturating_add(row.saturating_mul(int(b"Height", b"H")));
        }
        let mut j = from;
        while j + 1 < self.s.len() {
            let before = j == start || is_ws(self.s[j - 1]) || j == from;
            let after = self
                .s
                .get(j + 2)
                .is_none_or(|&b| is_ws(b) || is_delim(b));
            if &self.s[j..j + 2] == b"EI" && before && after && self.plausible_after(j + 2) {
                let mut end = j;
                if end > from && is_ws(self.s[end - 1]) {
                    end -= 1;
                }
                self.i = j + 2;
                return Ok(Op {
                    name: b"BI".to_vec(),
                    args: vec![Operand::Dict(dict)],
                    data: self.s[start..end].to_vec(),
                });
            }
            j += 1;
        }
        unsupported("an unfinished picture in the page")
    }

    /// Whether what follows an `EI` looks like page content, not pixels.
    fn plausible_after(&self, i: usize) -> bool {
        self.s[i..]
            .iter()
            .take(16)
            .all(|&b| is_ws(b) || (32..127).contains(&b))
    }
}

fn decode_name(w: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(w.len());
    let mut i = 0;
    while i < w.len() {
        if w[i] == b'#'
            && let Some(h) = w
                .get(i + 1..i + 3)
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(h);
            i += 3;
        } else {
            out.push(w[i]);
            i += 1;
        }
    }
    out
}

/// Numbers as readers parse them, including sloppy ones ("--5", "1.2.3").
fn parse_num(w: &[u8]) -> f64 {
    let s = String::from_utf8_lossy(w);
    if let Ok(n) = s.parse::<f64>()
        && !s.contains(['e', 'E', 'n', 'i'])
    {
        return n;
    }
    let neg = s.starts_with('-');
    let body = s.trim_start_matches(['-', '+']);
    let mut dot = false;
    let t: String = body
        .chars()
        .take_while(|&c| c.is_ascii_digit() || (c == '.' && !std::mem::replace(&mut dot, true)))
        .collect();
    let n = t.parse::<f64>().unwrap_or(0.);
    if neg { -n } else { n }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(s: &[u8]) -> Vec<Op> {
        let mut l = Lexer::new(s);
        std::iter::from_fn(|| l.next_op().unwrap()).collect()
    }

    #[test]
    fn strings_and_arrays() {
        let ops = all(b"[(a\\(b\\)\\101) -12.5 <4142>] TJ % secret comment\n/F#31 9 Tf");
        assert_eq!(ops.len(), 2);
        assert_eq!(
            ops[0].args[0],
            Operand::Array(vec![
                Operand::Str(b"a(b)A".to_vec()),
                Operand::Num(-12.5),
                Operand::Str(b"AB".to_vec())
            ])
        );
        assert_eq!(ops[1].args[0], Operand::Name(b"F1".to_vec()));
    }

    #[test]
    fn inline_images() {
        let ops = all(b"q BI /W 2 /H 1 /BPC 8 /CS /G ID \x45\x49 EI Q");
        assert_eq!(ops[1].name, b"BI");
        assert_eq!(ops[1].data, b"EI");
        assert_eq!(ops[2].name, b"Q");
    }

    #[test]
    fn damaged_streams_are_refused() {
        assert!(Lexer::new(b"(abc").next_op().is_err());
        assert!(Lexer::new(b"[1 2").next_op().is_err());
        assert!(Lexer::new(b") Tj").next_op().is_err());
    }
}
