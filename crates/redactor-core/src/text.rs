//! A page's text as something to search, with every character's place.
//!
//! PDFs store text in drawing order, which on forms can be far from reading
//! order, so a page has several views: as drawn, as read (top to bottom,
//! left to right), and as recognized from its picture. A search runs on all.

use unicode_normalization::UnicodeNormalization;

use crate::geom::{Matrix, Rect};
use crate::ocr::Word;
use crate::pdfium::RawChar;

pub const NONE: u32 = u32::MAX;

#[derive(Debug, Clone)]
pub struct Char {
    pub ch: String,
    /// Display space (points as shown, origin top-left).
    pub rect: Rect,
    pub size: f64,
    /// Quarter turns the text is shown turned by.
    pub turn: u8,
    pub ocr: bool,
    /// Starts a recognized word.
    pub starts: bool,
    /// Part of a word recognized with little confidence.
    pub doubt: bool,
    pub font: u64,
}

#[derive(Debug, Clone)]
pub struct View {
    pub text: String,
    /// For every byte, its character (or [`NONE`]).
    pub map: Vec<u32>,
    pub ocr: bool,
    /// Quarter turns its text is shown turned by.
    pub turn: u8,
}

#[derive(Debug, Clone, Default)]
pub struct PageText {
    pub chars: Vec<Char>,
    pub views: Vec<View>,
}

// MARK: - Building

/// The letter as search sees it: plain, without accents.
pub fn fold(s: &str) -> String {
    s.nfkd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c) && *c != '\u{ad}')
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{201b}' | '`' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            c if c.is_whitespace() => ' ',
            c => c,
        })
        .collect()
}

impl PageText {
    pub fn new(raw: &[RawChar], display: &Matrix, words: &[Word], size: (f64, f64)) -> Self {
        let mut chars: Vec<Char> = raw
            .iter()
            .map(|c| {
                // The text's direction as shown.
                let (dx, dy) = (c.angle.cos(), c.angle.sin());
                let sx = display.a * dx + display.c * dy;
                let sy = display.b * dx + display.d * dy;
                let turn = if sx.abs() >= sy.abs() {
                    if sx >= 0. { 0 } else { 2 }
                } else if sy >= 0. {
                    1
                } else {
                    3
                };
                Char {
                    ch: fold(&c.ch),
                    rect: display.map_rect(&c.rect),
                    size: c.size.max(1.),
                    turn,
                    ocr: false,
                    starts: false,
                    doubt: false,
                    font: c.font,
                }
            })
            .collect();
        let native = chars.len();
        for w in words {
            let r = Rect::new(
                w.rect.x0 * size.0,
                w.rect.y0 * size.1,
                w.rect.x1 * size.0,
                w.rect.y1 * size.1,
            );
            let n = w.text.chars().count().max(1) as f64;
            for (i, c) in w.text.chars().enumerate() {
                let starts = i == 0;
                let i = i as f64;
                chars.push(Char {
                    ch: fold(&c.to_string()),
                    rect: Rect::new(
                        r.x0 + r.w() * i / n,
                        r.y0,
                        r.x0 + r.w() * (i + 1.) / n,
                        r.y1,
                    ),
                    size: r.h().max(1.),
                    turn: 0,
                    ocr: true,
                    starts,
                    doubt: w.doubt,
                    font: 0,
                });
            }
        }
        let mut views = Vec::new();
        if native > 0 {
            views.push(drawn(&chars[..native]));
            for turn in 0..4 {
                if let Some(v) = visual(&chars, false, turn) {
                    views.push(v);
                }
            }
        }
        if chars.len() > native
            && let Some(v) = visual(&chars, true, 0)
        {
            views.push(v);
        }
        PageText { chars, views }
    }

    /// The text as read, for people and models.
    pub fn reading(&self) -> &str {
        let native = self.views.iter().skip(1).find(|v| !v.ocr);
        let ocr = self.views.iter().find(|v| v.ocr);
        match (native, ocr) {
            (Some(n), Some(o)) if o.text.len() > n.text.len() * 2 => &o.text,
            (Some(n), _) => &n.text,
            (None, Some(o)) => &o.text,
            (None, None) => "",
        }
    }

    /// Where a range of a view's text is: one rectangle per stretch.
    /// Whether any of the range was recognized with little confidence.
    pub fn doubtful(&self, view: &View, start: usize, end: usize) -> bool {
        view.map[start..end]
            .iter()
            .any(|&i| i != NONE && self.chars[i as usize].doubt)
    }

    pub fn rects(&self, view: &View, start: usize, end: usize) -> Vec<Rect> {
        let mut out: Vec<(Rect, f64)> = Vec::new();
        let mut last = NONE;
        for &i in &view.map[start..end] {
            if i == NONE || i == last {
                continue;
            }
            last = i;
            let c = &self.chars[i as usize];
            if c.ch.trim().is_empty() {
                continue;
            }
            match out.last_mut() {
                Some((r, size)) if joins(r, &c.rect, size.max(c.size), c.turn) => {
                    *r = r.union(&c.rect);
                    *size = size.max(c.size);
                }
                _ => out.push((c.rect, c.size)),
            }
        }
        out.into_iter().map(|(r, _)| r).collect()
    }

    /// Text near a place (left of it and above), in lower case: what a form
    /// says the value there is.
    pub fn around(&self, r: &Rect, turn: u8, reach: f64) -> String {
        let r = upright(r, turn);
        let left = Rect::new(r.x0 - reach, r.y0 - 1., r.x1 + 1., r.y1 + 1.);
        let above = Rect::new(r.x0 - 100., r.y0 - 26., r.x1 + 140., r.y0 + 1.);
        let mut s = String::new();
        for v in &self.views {
            let mut last = NONE;
            let mut gap = false;
            for &i in &v.map {
                if i == NONE {
                    gap = true;
                    continue;
                }
                if i == last {
                    continue;
                }
                last = i;
                let c = &self.chars[i as usize];
                let at = upright(&c.rect, turn);
                let (x, y) = (at.cx(), at.cy());
                if left.contains(x, y) || above.contains(x, y) {
                    if gap {
                        s.push(' ');
                    }
                    s.push_str(&c.ch);
                    gap = false;
                } else {
                    gap = true;
                }
            }
            s.push(' ');
        }
        s.to_lowercase()
    }
}

/// Turned text's place as if it were upright (only for comparing places).
pub fn upright(r: &Rect, turn: u8) -> Rect {
    match turn {
        1 => Rect::new(r.y0, -r.x1, r.y1, -r.x0),
        2 => Rect::new(-r.x1, -r.y1, -r.x0, -r.y0),
        3 => Rect::new(-r.y1, r.x0, -r.y0, r.x1),
        _ => *r,
    }
}

fn joins(r: &Rect, c: &Rect, size: f64, turn: u8) -> bool {
    if turn % 2 == 0 {
        let overlap = r.y1.min(c.y1) - r.y0.max(c.y0);
        let gap = (c.x0 - r.x1).max(r.x0 - c.x1);
        overlap > 0.4 * r.h().min(c.h()) && gap < 2.5 * size
    } else {
        let overlap = r.x1.min(c.x1) - r.x0.max(c.x0);
        let gap = (c.y0 - r.y1).max(r.y0 - c.y1);
        overlap > 0.4 * r.w().min(c.w()) && gap < 2.5 * size
    }
}

// MARK: - Views

#[derive(Default)]
struct Builder {
    text: String,
    map: Vec<u32>,
}

impl Builder {
    fn push(&mut self, s: &str, i: u32) {
        self.text.push_str(s);
        self.map.resize(self.text.len(), i);
    }
    fn gap(&mut self, c: &str) {
        if !self.text.is_empty() && !self.text.ends_with(['\n', '\t', ' ']) {
            self.push(c, NONE);
        } else if c == "\n" && !self.text.is_empty() && !self.text.ends_with('\n') {
            self.push(c, NONE);
        }
    }
}

fn drawn(chars: &[Char]) -> View {
    let mut b = Builder::default();
    let mut prev: Option<&Char> = None;
    for (i, c) in chars.iter().enumerate() {
        if c.ch.trim().is_empty() {
            b.gap(" ");
            continue;
        }
        if let Some(p) = prev {
            let size = p.size.max(c.size);
            let along = if c.turn % 2 == 0 {
                (c.rect.x0 - p.rect.x1).abs().min((p.rect.x0 - c.rect.x1).abs())
            } else {
                (c.rect.y0 - p.rect.y1).abs().min((p.rect.y0 - c.rect.y1).abs())
            };
            if !joins(&p.rect, &c.rect, size, c.turn) {
                b.gap("\n");
            } else if along > 1.8 * size {
                b.gap("\t");
            } else if along > 0.22 * size {
                b.gap(" ");
            }
        }
        b.push(&c.ch, i as u32);
        prev = Some(c);
    }
    View {
        text: b.text,
        map: b.map,
        ocr: false,
        turn: 0,
    }
}

/// Lines from top to bottom, characters from left to right.
fn visual(chars: &[Char], ocr: bool, turn: u8) -> Option<View> {
    struct Item {
        i: usize,
        r: Rect,
        size: f64,
    }
    // Turned text is turned upright first.
    let upright = |r: &Rect| upright(r, turn);
    let mut items: Vec<Item> = chars
        .iter()
        .enumerate()
        .filter(|(_, c)| c.ocr == ocr && c.turn == turn && !c.ch.trim().is_empty())
        .map(|(i, c)| Item {
            i,
            r: upright(&c.rect),
            size: c.size,
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    items.sort_by(|a, b| a.r.cy().total_cmp(&b.r.cy()));
    let mut lines: Vec<(f64, f64, Vec<Item>)> = Vec::new();
    for it in items {
        let (cy, h) = (it.r.cy(), it.r.h());
        match lines
            .iter_mut()
            .rev()
            .take(6)
            .find(|(y, lh, _)| (cy - *y).abs() < 0.42 * h.min(*lh).max(2.))
        {
            Some((y, _, v)) => {
                *y += (cy - *y) / (v.len() as f64 + 1.);
                v.push(it);
            }
            None => lines.push((cy, h, vec![it])),
        }
    }
    let mut b = Builder::default();
    for (_, _, mut line) in lines {
        line.sort_by(|a, b| a.r.x0.total_cmp(&b.r.x0));
        // The same letter drawn twice (fake bold).
        let mut kept: Vec<Item> = Vec::new();
        for it in line {
            let twin = kept.last().is_some_and(|k| {
                chars[k.i].ch == chars[it.i].ch && (k.r.x0 - it.r.x0).abs() < 0.12 * it.size
            });
            if !twin {
                kept.push(it);
            }
        }
        let gaps: Vec<f64> = kept
            .windows(2)
            .map(|w| (w[1].r.x0 - w[0].r.x1) / w[0].size.max(w[1].size))
            .collect();
        let comb = combs(
            &kept
                .iter()
                .map(|k| (k.r.cx(), k.size))
                .collect::<Vec<_>>(),
            &gaps,
        );
        for (n, it) in kept.iter().enumerate() {
            if n > 0 && !comb[n - 1] {
                if gaps[n - 1] > 1.8 {
                    b.gap("\t");
                } else if gaps[n - 1] > 0.2 || chars[it.i].starts {
                    b.gap(" ");
                }
            }
            b.push(&chars[it.i].ch, it.i as u32);
        }
        b.gap("\n");
    }
    Some(View {
        text: b.text,
        map: b.map,
        ocr,
        turn,
    })
}

/// Which gaps lie inside boxes with one letter each (evenly spaced).
fn combs(at: &[(f64, f64)], gaps: &[f64]) -> Vec<bool> {
    let mut out = vec![false; gaps.len()];
    let pitch: Vec<f64> = at.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let mut i = 0;
    while i < gaps.len() {
        if gaps[i] <= 0.2 || pitch[i] > 4. * at[i].1 {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < gaps.len() && gaps[j] > 0.2 && (pitch[j] - pitch[i]).abs() < 0.14 * pitch[i] {
            j += 1;
        }
        if j - i >= 4 {
            out[i..j].fill(true);
        }
        i = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(s: &str, x: f64, y: f64, pitch: f64) -> Vec<RawChar> {
        s.chars()
            .enumerate()
            .map(|(i, c)| RawChar {
                ch: c.to_string(),
                rect: Rect::new(x + i as f64 * pitch, y, x + i as f64 * pitch + 5., y + 10.),
                size: 10.,
                angle: 0.,
                font: 0,
            })
            .collect()
    }

    fn page(raw: &[RawChar]) -> PageText {
        let p = Rect::new(0., 0., 612., 792.);
        PageText::new(raw, &crate::geom::display_matrix(&p, 0), &[], (612., 792.))
    }

    #[test]
    fn reads_in_order() {
        let mut r = raw("World", 100., 700., 5.);
        r.extend(raw("Hello", 50., 700., 5.));
        r.extend(raw("Top", 50., 750., 5.));
        assert_eq!(page(&r).views[1].text, "Top\nHello\tWorld\n");
    }

    #[test]
    fn combs_are_joined() {
        let p = page(&raw("123456789", 100., 700., 14.));
        assert_eq!(p.views[1].text, "123456789\n");
        let v = &p.views[1];
        assert_eq!(p.rects(v, 0, 9).len(), 1);
    }

    #[test]
    fn folding() {
        assert_eq!(fold("Müller’s \u{fb01}le—x"), "Muller's file-x");
    }
}
