//! Redactor's engine. See docs/DESIGN.md.

pub mod error;
pub mod font;
pub mod geom;
pub mod image;
pub mod lexer;
pub mod normalize;
pub mod ocr;
pub mod pdfium;
pub mod rewrite;
mod std14;
pub mod detect;
pub mod export;
pub mod session;
pub mod text;
