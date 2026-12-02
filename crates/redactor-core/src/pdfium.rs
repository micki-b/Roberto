//! PDFium: reads text with positions and renders pages.
//!
//! PDFium can be loaded once per process and is tied to the thread that
//! loaded it, so it lives on one service thread. [`Pdfium`] is a cloneable
//! handle; [`Doc`] is a document open on that thread.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};

use pdfium_render::prelude as pr;

use crate::error::{Error, Result};
use crate::geom::Rect;

type Job = Box<dyn FnOnce(&mut Service<'_>) + Send>;

struct Service<'a> {
    lib: &'a pr::Pdfium,
    docs: HashMap<u64, pr::PdfDocument<'a>>,
    next: u64,
}

#[derive(Clone)]
pub struct Pdfium {
    tx: Sender<Job>,
}

pub struct Doc {
    pdfium: Pdfium,
    id: u64,
    pub pages: usize,
}

/// A character and where it is (page space).
#[derive(Debug, Clone)]
pub struct RawChar {
    pub ch: String,
    pub rect: Rect,
    pub size: f64,
    /// Radians, counterclockwise.
    pub angle: f64,
    /// The font, to tell a form's own text from what was filled in.
    pub font: u64,
}

/// Rows top to bottom, as the page is shown.
#[derive(Debug, Clone)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    /// RGB
    pub pixels: Vec<u8>,
}

impl Bitmap {
    /// One byte per pixel, as bright as the color looks.
    pub fn gray(&self) -> Vec<u8> {
        let (rgb, _) = self.pixels.as_chunks::<3>();
        rgb.iter()
            .map(|p| ((u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000) as u8)
            .collect()
    }

    pub fn png(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, self.width, self.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc.write_header().map_err(other)?;
        w.write_image_data(&self.pixels).map_err(other)?;
        w.finish().map_err(other)?;
        Ok(out)
    }
}

fn other(e: impl std::fmt::Display) -> Error {
    Error::Other(e.to_string())
}

impl Pdfium {
    /// Loads the library from `dir`. Call once per process.
    pub fn load(dir: &Path) -> Result<Self> {
        let path = pr::Pdfium::pdfium_platform_library_name_at_path(dir);
        let (tx, rx) = mpsc::channel::<Job>();
        let (ready, is_ready) = mpsc::channel();
        std::thread::Builder::new()
            .name("pdfium".into())
            .spawn(move || {
                let lib = match pr::Pdfium::bind_to_library(path) {
                    Ok(b) => pr::Pdfium::new(b),
                    Err(e) => {
                        let _ = ready.send(Err(other(e)));
                        return;
                    }
                };
                let _ = ready.send(Ok(()));
                let mut s = Service {
                    lib: &lib,
                    docs: HashMap::new(),
                    next: 1,
                };
                for job in rx {
                    // One bad PDF must not take the service down.
                    let _ =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut s)));
                }
            })
            .map_err(other)?;
        is_ready.recv().map_err(other)??;
        Ok(Self { tx })
    }

    fn ask<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Service<'_>) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(Box::new(move |s| {
                let _ = tx.send(f(s));
            }))
            .map_err(|_| Error::Other("PDFium stopped".into()))?;
        rx.recv()
            .unwrap_or_else(|_| Err(Error::Unreadable("PDFium failed on it".into())))
    }

    pub fn open(&self, bytes: Vec<u8>) -> Result<Doc> {
        let (id, pages) = self.ask(move |s| {
            let doc = s
                .lib
                .load_pdf_from_byte_vec(bytes, None)
                .map_err(|e| Error::Unreadable(format!("{e:?}")))?;
            let n = doc.pages().len() as usize;
            let id = s.next;
            s.next += 1;
            s.docs.insert(id, doc);
            Ok((id, n))
        })?;
        Ok(Doc {
            pdfium: self.clone(),
            id,
            pages,
        })
    }

    /// Reads and writes a damaged PDF, which repairs it.
    pub fn repair(&self, bytes: Vec<u8>, password: Option<String>) -> Result<Vec<u8>> {
        self.ask(move |s| {
            s.lib
                .load_pdf_from_byte_vec(bytes, password.as_deref())
                .and_then(|d| d.save_to_bytes())
                .map_err(|e| Error::Unreadable(format!("{e:?}")))
        })
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        let id = self.id;
        let _ = self.pdfium.tx.send(Box::new(move |s| {
            s.docs.remove(&id);
        }));
    }
}

pub type SharedDoc = Arc<Doc>;

impl Doc {
    fn with_page<T: Send + 'static>(
        &self,
        page: usize,
        f: impl FnOnce(&pr::PdfPage<'_>) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let id = self.id;
        self.pdfium.ask(move |s| {
            let doc = s
                .docs
                .get(&id)
                .ok_or_else(|| Error::Other("the document was closed".into()))?;
            let page = doc
                .pages()
                .get(page as pr::PdfPageIndex)
                .map_err(|e| Error::Unreadable(format!("{e:?}")))?;
            f(&page)
        })
    }

    /// Every character on the page, in the order it is drawn.
    pub fn chars(&self, page: usize) -> Result<Vec<RawChar>> {
        self.with_page(page, |p| {
            let text = p.text().map_err(|e| Error::Unreadable(format!("{e:?}")))?;
            let mut out = Vec::new();
            for c in text.chars().iter() {
                if c.is_generated().unwrap_or(false) {
                    continue;
                }
                let Some(ch) = c.unicode_string() else {
                    continue;
                };
                let size = f64::from(c.scaled_font_size().value).abs();
                let tight = c.tight_bounds().ok().map(to_rect);
                let loose = c.loose_bounds().ok().map(to_rect);
                // Some fonts claim to be several lines tall.
                let rect = match (loose, tight) {
                    (Some(l), Some(t)) if size > 0.5 && l.h().min(l.w()) > size * 1.7 => {
                        if t.area() > 0. { t } else { l }
                    }
                    (Some(l), _) => l,
                    (None, Some(t)) => t,
                    (None, None) => continue,
                };
                if !rect.is_finite() {
                    continue;
                }
                out.push(RawChar {
                    ch,
                    rect,
                    size,
                    angle: f64::from(c.angle_radians().unwrap_or(0.)),
                    font: {
                        use std::hash::{Hash, Hasher};
                        let mut h = std::hash::DefaultHasher::new();
                        c.font_name().hash(&mut h);
                        h.finish()
                    },
                });
            }
            Ok(out)
        })
    }

    /// Renders a page, `scale` pixels per point (at most `max_side` pixels).
    pub fn render(&self, page: usize, scale: f64, max_side: u32) -> Result<Bitmap> {
        self.with_page(page, move |p| {
            let (w, h) = (f64::from(p.width().value), f64::from(p.height().value));
            let scale = scale.min(f64::from(max_side) / w.max(h).max(1.));
            let (pw, ph) = (
                (w * scale).round().max(1.) as i32,
                (h * scale).round().max(1.) as i32,
            );
            let config = pr::PdfRenderConfig::new().set_target_size(pw, ph);
            let bmp = p
                .render_with_config(&config)
                .map_err(|e| Error::Unreadable(format!("{e:?}")))?;
            let rgba = bmp.as_rgba_bytes();
            let (width, height) = (bmp.width() as u32, bmp.height() as u32);
            let mut pixels = Vec::with_capacity((width * height * 3) as usize);
            for px in rgba.chunks_exact(4) {
                pixels.extend_from_slice(&px[..3]);
            }
            Ok(Bitmap {
                width,
                height,
                pixels,
            })
        })
    }
}

fn to_rect(r: pr::PdfRect) -> Rect {
    Rect::new(
        r.left().value.into(),
        r.bottom().value.into(),
        r.right().value.into(),
        r.top().value.into(),
    )
}
