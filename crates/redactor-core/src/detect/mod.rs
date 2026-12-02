//! Finds what may need to go. Nothing here removes anything: every finding
//! is reviewed by a person first.

pub mod ai;
pub mod labels;
pub mod patterns;
pub mod terms;
pub mod words;

use serde::{Deserialize, Serialize};

use crate::geom::Rect;
use crate::text::PageText;

// MARK: - Kinds

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Person,
    Ssn,
    Ein,
    Ptin,
    Address,
    Birth,
    Phone,
    Email,
    Bank,
    Card,
    Id,
    Pin,
    Employer,
    Preparer,
    Occupation,
    Barcode,
    Signature,
    Picture,
    /// Exact text and plain-language rules.
    Text,
    /// Boxes drawn by hand.
    Area,
}

impl Kind {
    pub const ALL: [Kind; 20] = [
        Kind::Person,
        Kind::Ssn,
        Kind::Ein,
        Kind::Ptin,
        Kind::Address,
        Kind::Birth,
        Kind::Phone,
        Kind::Email,
        Kind::Bank,
        Kind::Card,
        Kind::Id,
        Kind::Pin,
        Kind::Employer,
        Kind::Preparer,
        Kind::Occupation,
        Kind::Barcode,
        Kind::Signature,
        Kind::Picture,
        Kind::Text,
        Kind::Area,
    ];

    /// The label, as in `{PERSON_1}`.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Person => "PERSON",
            Kind::Ssn => "SSN",
            Kind::Ein => "EIN",
            Kind::Ptin => "PTIN",
            Kind::Address => "ADDRESS",
            Kind::Birth => "BIRTH_DATE",
            Kind::Phone => "PHONE",
            Kind::Email => "EMAIL",
            Kind::Bank => "ACCOUNT",
            Kind::Card => "CARD",
            Kind::Id => "ID",
            Kind::Pin => "PIN",
            Kind::Employer => "ORGANIZATION",
            Kind::Preparer => "PREPARER",
            Kind::Occupation => "OCCUPATION",
            Kind::Barcode => "BARCODE",
            Kind::Signature => "SIGNATURE",
            Kind::Picture => "PICTURE",
            Kind::Text | Kind::Area => "REDACTED",
        }
    }

    /// Labels without a number: there is nothing to tell apart.
    pub fn unnumbered(self) -> bool {
        matches!(
            self,
            Kind::Barcode | Kind::Signature | Kind::Picture | Kind::Text | Kind::Area
        )
    }

    /// Found once, worth looking for everywhere.
    pub fn spreads(self) -> bool {
        matches!(
            self,
            Kind::Person
                | Kind::Ssn
                | Kind::Ein
                | Kind::Ptin
                | Kind::Address
                | Kind::Bank
                | Kind::Pin
                | Kind::Id
                | Kind::Employer
                | Kind::Preparer
        )
    }
}

// MARK: - Findings

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Term,
    Pattern,
    Form,
    Ai,
    Image,
    Manual,
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub kind: Kind,
    pub text: String,
    /// Display space.
    pub rects: Vec<Rect>,
    pub source: Source,
    /// Needs a decision before anything can be exported.
    pub unsure: bool,
    /// The same thing written differently shares a key, and so a label.
    pub key: String,
    pub why: String,
}

/// The value as compared: letters and digits in lower case.
pub fn key_of(s: &str) -> String {
    crate::text::fold(s)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Drops findings covered by others, and joins the same one found in
/// several views.
pub fn merge(mut all: Vec<Finding>) -> Vec<Finding> {
    // The most certain first, then the largest.
    all.sort_by(|a, b| {
        (a.unsure, a.source)
            .cmp(&(b.unsure, b.source))
            .then(area(b).total_cmp(&area(a)))
    });
    let mut out: Vec<Finding> = Vec::new();
    for mut f in all {
        if f.rects.is_empty() {
            continue;
        }
        let covered = out.iter_mut().find(|o| {
            let share = covered(&f.rects, &o.rects);
            share > 0.75 || (o.key == f.key && share > 0.3)
        });
        match covered {
            Some(o) => {
                // The same thing seen twice (drawn text and recognized
                // text): take both places, so neither copy survives.
                if o.key == f.key && o.kind == f.kind {
                    for r in &f.rects {
                        if let Some(have) = o
                            .rects
                            .iter_mut()
                            .find(|h| h.intersection(r).is_some_and(|i| i.area() > 0.3 * r.area()))
                        {
                            // Only slightly off, or it would reach neighbors.
                            let u = have.union(r);
                            if u.area() < 1.6 * have.area() {
                                *have = u;
                            }
                        }
                    }
                }
            }
            None => {
                // A larger finding replaces smaller ones inside it.
                out.retain(|o| {
                    let stronger = match f.source {
                        Source::Term | Source::Pattern => true,
                        _ => o.source != Source::Term,
                    };
                    !(covered_by(o, &f) && stronger && !f.unsure)
                });
                // What others already take isn't taken twice.
                f.rects = f
                    .rects
                    .iter()
                    .flat_map(|r| without(*r, out.iter().flat_map(|o| &o.rects)))
                    .collect();
                if !f.rects.is_empty() {
                    out.push(f);
                }
            }
        }
    }
    out.sort_by(|a, b| {
        a.rects[0]
            .y0
            .total_cmp(&b.rects[0].y0)
            .then(a.rects[0].x0.total_cmp(&b.rects[0].x0))
    });
    out
}

/// The parts of a line of text left and right of others on it.
fn without<'a>(r: Rect, others: impl Iterator<Item = &'a Rect>) -> Vec<Rect> {
    let mut parts = vec![r];
    for o in others {
        let mut next = Vec::new();
        for p in parts {
            let same_line = o.y1.min(p.y1) - o.y0.max(p.y0) > 0.5 * p.h();
            if !same_line || !o.intersects(&p) {
                next.push(p);
                continue;
            }
            if o.x0 - p.x0 > 1.5 {
                next.push(Rect { x1: o.x0, ..p });
            }
            if p.x1 - o.x1 > 1.5 {
                next.push(Rect { x0: o.x1, ..p });
            }
        }
        parts = next;
    }
    parts
}

fn covered_by(a: &Finding, b: &Finding) -> bool {
    covered(&a.rects, &b.rects) > 0.95 && area(a) < area(b)
}

fn area(f: &Finding) -> f64 {
    f.rects.iter().map(Rect::area).sum()
}

/// The share of `a` that lies inside `b`.
pub fn covered(a: &[Rect], b: &[Rect]) -> f64 {
    let total: f64 = a.iter().map(Rect::area).sum();
    if total <= 0. {
        return 0.;
    }
    let inside: f64 = a
        .iter()
        .map(|r| {
            b.iter()
                .filter_map(|o| r.intersection(o))
                .map(|i| i.area())
                .sum::<f64>()
                .min(r.area())
        })
        .sum();
    inside / total
}

/// A finding for a range of one of the page's views.
pub(crate) fn finding(
    page: &PageText,
    view: usize,
    range: (usize, usize),
    kind: Kind,
    source: Source,
    unsure: bool,
    why: impl Into<String>,
) -> Finding {
    let v = &page.views[view];
    let text = v.text[range.0..range.1]
        .split_whitespace()
        .collect::<Vec<_>>();
    // Boxes with one digit each.
    let boxes = text.len() >= 5 && text.iter().all(|w| w.len() == 1);
    let text = text.join(if boxes { "" } else { " " });
    Finding {
        kind,
        key: if kind == Kind::Address {
            terms::address_key(&text)
        } else {
            key_of(&text)
        },
        text,
        rects: page.rects(v, range.0, range.1),
        source,
        // A word that may be misread may be something else.
        unsure: unsure || page.doubtful(v, range.0, range.1),
        why: why.into(),
    }
}
