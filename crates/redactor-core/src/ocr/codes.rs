//! Bar codes with rxing: every kind it reads (QR, PDF417, Data Matrix, Aztec,
//! MaxiCode and the linear ones), as Vision does.
//!
//! rxing tells where it read a code, not where the code ends: a linear code is
//! one scan line between the middles of its start and stop patterns, a QR code
//! the middles of its corner squares. So each place grows until there is blank
//! all round, as wide as five of the code's narrowest bars: wider than any gap
//! in a code (at most four), narrower than the margin a code needs (ten).

use rxing::common::HybridBinarizer;
use rxing::multi::{GenericMultipleBarcodeReader, MultipleBarcodeReader};
use rxing::{BinaryBitmap, DecodeHints, Exceptions, Luma8Source, MultiUseMultiFormatReader, Point};

use crate::error::{Error, Result};
use crate::geom::Rect;
use crate::pdfium::Bitmap;

/// Darker than this is ink.
const INK: u8 = 128;

/// Bar codes, as fractions of the picture, origin top-left.
pub fn find(bitmap: &Bitmap) -> Result<Vec<Rect>> {
    let gray = Gray::of(bitmap);
    let source =
        Luma8Source::new_with_slice(&gray.px, gray.w as u32, gray.h as u32).map_err(failed)?;
    let mut reader = GenericMultipleBarcodeReader::new(MultiUseMultiFormatReader::default());
    let hints = DecodeHints {
        TryHarder: Some(true),
        ..Default::default()
    };
    let found = match reader
        .decode_multiple_with_hints(&mut BinaryBitmap::new(HybridBinarizer::new(source)), &hints)
    {
        Ok(f) => f,
        Err(Exceptions::NotFoundException(_)) => return Ok(Vec::new()),
        Err(e) => return Err(failed(e)),
    };
    let (w, h) = (gray.w as f64, gray.h as f64);
    let mut out: Vec<Rect> = Vec::new();
    for r in &found {
        let Some((x0, y0, x1, y1)) = gray.grow(r.getPoints()) else {
            continue;
        };
        let rect = Rect::new(
            x0 as f64 / w,
            y0 as f64 / h,
            (x1 + 1) as f64 / w,
            (y1 + 1) as f64 / h,
        );
        // A code can be read more than once.
        if !out.iter().any(|o| o.contains(rect.cx(), rect.cy())) {
            out.push(rect);
        }
    }
    Ok(out)
}

fn failed(e: impl std::fmt::Display) -> Error {
    Error::Other(format!("Looking for bar codes failed: {e}"))
}

struct Gray {
    px: Vec<u8>,
    w: usize,
    h: usize,
}

impl Gray {
    fn of(b: &Bitmap) -> Self {
        Gray {
            px: b.gray(),
            w: b.width as usize,
            h: b.height as usize,
        }
    }

    fn ink(&self, x: usize, y: usize) -> bool {
        self.px[y * self.w + x] < INK
    }

    /// The smallest box around the points with blank beyond each edge, and a
    /// pixel of that blank, inclusive. A code without its margin grows into its
    /// neighbors: too much is covered, never too little.
    fn grow(&self, points: &[Point]) -> Option<(usize, usize, usize, usize)> {
        if points.is_empty() || self.w == 0 || self.h == 0 {
            return None;
        }
        let clamp = |v: f32, max: usize| (v.max(0.) as usize).min(max - 1);
        let (mut x0, mut y0, mut x1, mut y1) = (self.w - 1, self.h - 1, 0, 0);
        for p in points {
            let (x, y) = (clamp(p.x, self.w), clamp(p.y, self.h));
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        let blank = 5 * self.module(x0, x1, (y0 + y1) / 2);
        let column = |x: usize, y0: usize, y1: usize| (y0..=y1).any(|y| self.ink(x, y));
        let row = |y: usize, x0: usize, x1: usize| (x0..=x1).any(|x| self.ink(x, y));
        loop {
            let mut moved = false;
            if let Some(x) = (x0.saturating_sub(blank)..x0)
                .rev()
                .find(|&x| column(x, y0, y1))
            {
                (x0, moved) = (x, true);
            }
            if let Some(x) = (x1 + 1..(x1 + 1 + blank).min(self.w)).find(|&x| column(x, y0, y1)) {
                (x1, moved) = (x, true);
            }
            if let Some(y) = (y0.saturating_sub(blank)..y0)
                .rev()
                .find(|&y| row(y, x0, x1))
            {
                (y0, moved) = (y, true);
            }
            if let Some(y) = (y1 + 1..(y1 + 1 + blank).min(self.h)).find(|&y| row(y, x0, x1)) {
                (y1, moved) = (y, true);
            }
            if !moved {
                return Some((
                    x0.saturating_sub(1),
                    y0.saturating_sub(1),
                    (x1 + 1).min(self.w - 1),
                    (y1 + 1).min(self.h - 1),
                ));
            }
        }
    }

    /// The width of a narrow bar on a row between two places, in pixels: a
    /// quarter of the bars are narrower (specks in scans don't count).
    fn module(&self, x0: usize, x1: usize, y: usize) -> usize {
        let mut runs = Vec::new();
        let mut run = 0;
        for x in x0..=x1 {
            if self.ink(x, y) {
                run += 1;
            } else if run > 0 {
                runs.push(run);
                run = 0;
            }
        }
        if run > 0 {
            runs.push(run);
        }
        runs.sort_unstable();
        runs.get(runs.len() / 4).copied().unwrap_or(1).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: usize, h: usize, ink: &[(usize, usize, usize, usize)]) -> Gray {
        let mut px = vec![255u8; w * h];
        for &(x0, y0, x1, y1) in ink {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    px[y * w + x] = 0;
                }
            }
        }
        Gray { px, w, h }
    }

    #[test]
    fn a_scan_line_grows_to_the_whole_code() {
        // Bars from x 10 to 30, rows 20 to 40; read along row 30.
        let bars: Vec<_> = (10..=30).step_by(4).map(|x| (x, 20, x + 1, 40)).collect();
        let g = picture(60, 60, &bars);
        let line = [Point { x: 10., y: 30. }, Point { x: 31., y: 30. }];
        // One blank column or row beyond the ink on each side.
        assert_eq!(g.grow(&line), Some((9, 19, 32, 41)));
    }

    #[test]
    fn ink_touching_the_code_is_covered_too() {
        let g = picture(60, 60, &[(10, 10, 20, 20), (21, 15, 40, 16)]);
        let (_, _, x1, _) = g.grow(&[Point { x: 15., y: 15. }]).unwrap();
        assert_eq!(x1, 41);
    }

    #[test]
    fn read_from_inside_the_code() {
        // Bars two wide, gaps three wide; read between the middles of the outer bars.
        let bars: Vec<_> = (10..=40).step_by(5).map(|x| (x, 20, x + 1, 30)).collect();
        let g = picture(80, 60, &bars);
        let line = [Point { x: 13., y: 25. }, Point { x: 38., y: 25. }];
        assert_eq!(g.grow(&line), Some((9, 19, 42, 31)));
    }

    #[test]
    fn stops_at_the_picture_edge() {
        let g = picture(20, 20, &[(0, 0, 19, 19)]);
        assert_eq!(g.grow(&[Point { x: 5., y: 5. }]), Some((0, 0, 19, 19)));
    }
}
