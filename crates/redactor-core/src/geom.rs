//! Matrices and rectangles.

use serde::{Deserialize, Serialize};

/// `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Matrix {
    pub const ID: Matrix = Matrix::new(1., 0., 0., 1., 0., 0.);

    pub const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self { a, b, c, d, e, f }
    }

    /// Applies `self` first, then `next`.
    pub fn then(&self, n: &Matrix) -> Matrix {
        Matrix {
            a: self.a * n.a + self.b * n.c,
            b: self.a * n.b + self.b * n.d,
            c: self.c * n.a + self.d * n.c,
            d: self.c * n.b + self.d * n.d,
            e: self.e * n.a + self.f * n.c + n.e,
            f: self.e * n.b + self.f * n.d + n.f,
        }
    }

    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    pub fn inverse(&self) -> Option<Matrix> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 || !det.is_finite() {
            return None;
        }
        Some(Matrix {
            a: self.d / det,
            b: -self.b / det,
            c: -self.c / det,
            d: self.a / det,
            e: (self.c * self.f - self.d * self.e) / det,
            f: (self.b * self.e - self.a * self.f) / det,
        })
    }

    pub fn map_rect(&self, r: &Rect) -> Rect {
        let p = [
            self.apply(r.x0, r.y0),
            self.apply(r.x1, r.y0),
            self.apply(r.x0, r.y1),
            self.apply(r.x1, r.y1),
        ];
        Rect::around(p)
    }
}

/// A rectangle with `x0 <= x1` and `y0 <= y1`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self {
            x0: x0.min(x1),
            y0: y0.min(y1),
            x1: x0.max(x1),
            y1: y0.max(y1),
        }
    }

    pub fn around(points: impl IntoIterator<Item = (f64, f64)>) -> Self {
        let mut r = Rect {
            x0: f64::MAX,
            y0: f64::MAX,
            x1: f64::MIN,
            y1: f64::MIN,
        };
        for (x, y) in points {
            r.x0 = r.x0.min(x);
            r.y0 = r.y0.min(y);
            r.x1 = r.x1.max(x);
            r.y1 = r.y1.max(y);
        }
        r
    }

    pub fn w(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f64 {
        self.y1 - self.y0
    }
    pub fn area(&self) -> f64 {
        self.w().max(0.) * self.h().max(0.)
    }
    pub fn cx(&self) -> f64 {
        (self.x0 + self.x1) / 2.
    }
    pub fn cy(&self) -> f64 {
        (self.y0 + self.y1) / 2.
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
    pub fn contains_rect(&self, o: &Rect) -> bool {
        o.x0 >= self.x0 && o.x1 <= self.x1 && o.y0 >= self.y0 && o.y1 <= self.y1
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    pub fn intersection(&self, o: &Rect) -> Option<Rect> {
        self.intersects(o).then(|| Rect {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        })
    }
    pub fn union(&self, o: &Rect) -> Rect {
        Rect {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
    pub fn grow(&self, dx: f64, dy: f64) -> Rect {
        Rect {
            x0: self.x0 - dx,
            y0: self.y0 - dy,
            x1: self.x1 + dx,
            y1: self.y1 + dy,
        }
    }
    pub fn is_finite(&self) -> bool {
        self.x0.is_finite() && self.x1.is_finite() && self.y0.is_finite() && self.y1.is_finite()
    }
}

/// Page space (PDF points, y up) ↔ display space (points as the page is
/// shown, origin top-left, y down, page rotation applied).
pub fn display_matrix(page: &Rect, rotate: i64) -> Matrix {
    match rotate.rem_euclid(360) {
        90 => Matrix::new(0., 1., 1., 0., -page.y0, -page.x0),
        180 => Matrix::new(-1., 0., 0., 1., page.x1, -page.y0),
        270 => Matrix::new(0., -1., -1., 0., page.y1, page.x1),
        _ => Matrix::new(1., 0., 0., -1., -page.x0, page.y1),
    }
}

pub fn display_size(page: &Rect, rotate: i64) -> (f64, f64) {
    match rotate.rem_euclid(360) {
        90 | 270 => (page.h(), page.w()),
        _ => (page.w(), page.h()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_corners() {
        let p = Rect::new(10., 20., 110., 220.);
        // Where the page's bottom-left corner is shown.
        assert_eq!(display_matrix(&p, 0).apply(10., 20.), (0., 200.));
        assert_eq!(display_matrix(&p, 90).apply(10., 20.), (0., 0.));
        assert_eq!(display_matrix(&p, 180).apply(10., 20.), (100., 0.));
        assert_eq!(display_matrix(&p, 270).apply(10., 20.), (200., 100.));
        for r in [0, 90, 180, 270] {
            let m = display_matrix(&p, r);
            let id = m.then(&m.inverse().unwrap());
            assert!((id.a - 1.).abs() < 1e-9 && id.e.abs() < 1e-9);
        }
    }
}
