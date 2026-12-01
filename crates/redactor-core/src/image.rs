//! Removes pixels from pictures.
//!
//! PDF pictures come in many encodings. Rather than decoding each, the
//! picture is drawn alone by PDFium at its own resolution, the pixels are
//! replaced, and the result is stored as a new picture. The old one is no
//! longer referenced and isn't written.

use std::collections::BTreeMap;
use std::io::Write;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

use crate::error::{Error, Result, unsupported};
use crate::font;
use crate::geom::{Matrix, Rect};
use crate::pdfium::{Bitmap, Pdfium};
use crate::rewrite::Eraser;

const MAX_PIXELS: i64 = 120_000_000;

pub struct PixelEraser<'a> {
    pub pdfium: &'a Pdfium,
}

impl Eraser for PixelEraser<'_> {
    fn erase(
        &mut self,
        doc: &mut Document,
        image: &Stream,
        to_page: &Matrix,
        rects: &[Rect],
    ) -> Result<ObjectId> {
        let int = |k: &[u8]| font::get(doc, &image.dict, k).and_then(font::number);
        let (w, h) = (
            int(b"Width").unwrap_or(0.) as i64,
            int(b"Height").unwrap_or(0.) as i64,
        );
        if w <= 0 || h <= 0 || w * h > MAX_PIXELS {
            return unsupported("a picture of an unusual size");
        }
        let is_mask = matches!(
            font::get(doc, &image.dict, b"ImageMask"),
            Some(Object::Boolean(true))
        );
        if matches!(font::get(doc, &image.dict, b"Mask"), Some(Object::Array(_))) {
            return unsupported("a picture with a transparent color");
        }
        let mut bmp = self.draw(doc, image, w, h)?;
        let blank = blank_pixels(&mut bmp, to_page, rects);

        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"XObject".to_vec()));
        d.set("Subtype", Object::Name(b"Image".to_vec()));
        d.set("Width", w);
        d.set("Height", h);
        if let Ok(v @ Object::Boolean(_)) = image.dict.get(b"Interpolate") {
            d.set("Interpolate", v.clone());
        }
        // Transparency can show the shape of what was there.
        for key in [&b"SMask"[..], b"Mask"] {
            let m = font::get(doc, &image.dict, key).and_then(|o| match o {
                Object::Stream(s) => Some(s.clone()),
                _ => None,
            });
            if let Some(m) = m {
                let id = if key == b"SMask" {
                    self.soft_mask(doc, &m, to_page, rects)?
                } else {
                    self.erase(doc, &m, to_page, rects)?
                };
                d.set(key, Object::Reference(id));
            }
        }

        let gray = bmp
            .pixels
            .chunks_exact(3)
            .all(|p| p[0] == p[1] && p[1] == p[2]);
        let two_tone = gray && bmp.pixels.iter().all(|&v| v == 0 || v == 255);
        if is_mask {
            d.set("ImageMask", true);
            d.set("BitsPerComponent", 1);
            // 0 paints; drawn in black on white.
            return add_flate(doc, d, bits(&bmp, |i, v| v >= 128 || blank[i]));
        }
        if two_tone {
            d.set("ColorSpace", Object::Name(b"DeviceGray".to_vec()));
            d.set("BitsPerComponent", 1);
            return add_flate(doc, d, bits(&bmp, |_, v| v >= 128));
        }
        d.set("BitsPerComponent", 8);
        let data: Vec<u8> = if gray {
            bmp.pixels.iter().step_by(3).copied().collect()
        } else {
            bmp.pixels
        };
        d.set(
            "ColorSpace",
            Object::Name(if gray { b"DeviceGray".to_vec() } else { b"DeviceRGB".to_vec() }),
        );
        if is_lossy(image) && w <= 65_535 && h <= 65_535 {
            let jpeg = encode_jpeg(&data, w as u16, h as u16, gray)?;
            d.set("Filter", Object::Name(b"DCTDecode".to_vec()));
            return Ok(doc.add_object(Stream::new(d, jpeg).with_compression(false)));
        }
        add_flate(doc, d, data)
    }
}

impl PixelEraser<'_> {
    fn soft_mask(
        &mut self,
        doc: &mut Document,
        mask: &Stream,
        to_page: &Matrix,
        rects: &[Rect],
    ) -> Result<ObjectId> {
        let int = |k: &[u8]| font::get(doc, &mask.dict, k).and_then(font::number);
        let (w, h) = (
            int(b"Width").unwrap_or(0.) as i64,
            int(b"Height").unwrap_or(0.) as i64,
        );
        if w <= 0 || h <= 0 || w * h > MAX_PIXELS {
            return unsupported("a picture of an unusual size");
        }
        let mut bmp = self.draw(doc, mask, w, h)?;
        let blank = blank_pixels(&mut bmp, to_page, rects);
        let data = bmp
            .pixels
            .iter()
            .step_by(3)
            .zip(&blank)
            .map(|(&v, &b)| if b { 0 } else { v })
            .collect();
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"XObject".to_vec()));
        d.set("Subtype", Object::Name(b"Image".to_vec()));
        d.set("Width", w);
        d.set("Height", h);
        d.set("ColorSpace", Object::Name(b"DeviceGray".to_vec()));
        d.set("BitsPerComponent", 8);
        if let Ok(m) = mask.dict.get(b"Matte") {
            d.set("Matte", m.clone());
        }
        add_flate(doc, d, data)
    }

    /// The picture alone, one pixel per sample, without its transparency.
    fn draw(&self, doc: &Document, image: &Stream, w: i64, h: i64) -> Result<Bitmap> {
        let mut mini = Document::with_version("1.7");
        let mut map = BTreeMap::new();
        let mut image = image.clone();
        for k in [&b"SMask"[..], b"Mask", b"OC", b"Alternates", b"Metadata", b"StructParent"] {
            image.dict.remove(k);
        }
        let o = copy(doc, &mut mini, &Object::Stream(image), &mut map, 0)?;
        let img = mini.add_object(o);
        let content = mini.add_object(Stream::new(
            Dictionary::new(),
            format!("0 g q {w} 0 0 {h} 0 0 cm /I Do Q").into_bytes(),
        ));
        let pages = mini.new_object_id();
        let page = mini.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages,
            "MediaBox" => vec![0.into(), 0.into(), w.into(), h.into()],
            "Resources" => dictionary! { "XObject" => dictionary! { "I" => img } },
            "Contents" => content,
        });
        mini.objects.insert(
            pages,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1,
            }),
        );
        let root = mini.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        mini.trailer.set("Root", root);
        let mut bytes = Vec::new();
        mini.save_to(&mut bytes)
            .map_err(|e| Error::Other(e.to_string()))?;
        let bmp = self.pdfium.open(bytes)?.render(0, 1., u32::MAX)?;
        if (i64::from(bmp.width), i64::from(bmp.height)) != (w, h) {
            return unsupported("a picture that can't be drawn at its own size");
        }
        Ok(bmp)
    }
}

/// Copies an object and everything it refers to into another document.
pub fn copy(
    from: &Document,
    to: &mut Document,
    o: &Object,
    map: &mut BTreeMap<ObjectId, ObjectId>,
    depth: usize,
) -> Result<Object> {
    if depth > 24 {
        return unsupported("objects nested too deeply");
    }
    Ok(match o {
        Object::Reference(id) => {
            if let Some(n) = map.get(id) {
                return Ok(Object::Reference(*n));
            }
            let n = to.new_object_id();
            map.insert(*id, n);
            let target = from.objects.get(id).cloned().unwrap_or(Object::Null);
            let c = copy(from, to, &target, map, depth + 1)?;
            to.objects.insert(n, c);
            Object::Reference(n)
        }
        Object::Array(a) => Object::Array(
            a.iter()
                .map(|x| copy(from, to, x, map, depth + 1))
                .collect::<Result<_>>()?,
        ),
        Object::Dictionary(d) => Object::Dictionary(copy_dict(from, to, d, map, depth)?),
        Object::Stream(s) => {
            let mut s = s.clone();
            s.dict = copy_dict(from, to, &s.dict, map, depth)?;
            Object::Stream(s)
        }
        _ => o.clone(),
    })
}

fn copy_dict(
    from: &Document,
    to: &mut Document,
    d: &Dictionary,
    map: &mut BTreeMap<ObjectId, ObjectId>,
    depth: usize,
) -> Result<Dictionary> {
    let mut out = Dictionary::new();
    for (k, v) in d.iter() {
        out.set(k.clone(), copy(from, to, v, map, depth + 1)?);
    }
    Ok(out)
}

/// Whites out the pixels inside the rectangles; returns which ones.
fn blank_pixels(bmp: &mut Bitmap, to_page: &Matrix, rects: &[Rect]) -> Vec<bool> {
    let (w, h) = (bmp.width as usize, bmp.height as usize);
    let mut blank = vec![false; w * h];
    let Some(inv) = to_page.inverse() else {
        // Squashed flat: nothing of it can be shown, so nothing is kept.
        bmp.pixels.fill(255);
        blank.fill(true);
        return blank;
    };
    // Image space: the unit square, y up; rows go down.
    let px = 1. / w as f64;
    let py = 1. / h as f64;
    for r in rects {
        let b = inv.map_rect(r).grow(1.5 * px, 1.5 * py);
        let x0 = ((b.x0 * w as f64).floor().max(0.)) as usize;
        let x1 = ((b.x1 * w as f64).ceil().clamp(0., w as f64)) as usize;
        let y0 = (((1. - b.y1) * h as f64).floor().max(0.)) as usize;
        let y1 = (((1. - b.y0) * h as f64).ceil().clamp(0., h as f64)) as usize;
        // The reach of a pixel and a half on the page, for turned pictures.
        let reach = (to_page.a.hypot(to_page.b) * px).max(to_page.c.hypot(to_page.d) * py) * 1.5;
        let grown = r.grow(reach, reach);
        for y in y0..y1 {
            for x in x0..x1 {
                let (gx, gy) =
                    to_page.apply((x as f64 + 0.5) * px, 1. - (y as f64 + 0.5) * py);
                if grown.contains(gx, gy) {
                    let i = y * w + x;
                    blank[i] = true;
                    bmp.pixels[i * 3..i * 3 + 3].fill(255);
                }
            }
        }
    }
    blank
}

fn bits(bmp: &Bitmap, one: impl Fn(usize, u8) -> bool) -> Vec<u8> {
    let (w, h) = (bmp.width as usize, bmp.height as usize);
    let row = w.div_ceil(8);
    let mut out = vec![0u8; row * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if one(i, bmp.pixels[i * 3]) {
                out[y * row + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    out
}

fn is_lossy(s: &Stream) -> bool {
    let lossy = |o: &Object| {
        o.as_name()
            .is_ok_and(|n| n == b"DCTDecode" || n == b"JPXDecode")
    };
    match s.dict.get(b"Filter") {
        Ok(Object::Array(a)) => a.iter().any(lossy),
        Ok(o) => lossy(o),
        Err(_) => false,
    }
}

pub fn encode_jpeg(data: &[u8], w: u16, h: u16, gray: bool) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let enc = jpeg_encoder::Encoder::new(&mut out, 90);
    let color = if gray {
        jpeg_encoder::ColorType::Luma
    } else {
        jpeg_encoder::ColorType::Rgb
    };
    enc.encode(data, w, h, color)
        .map_err(|e| Error::Other(e.to_string()))?;
    Ok(out)
}

pub fn add_flate(doc: &mut Document, mut d: Dictionary, data: Vec<u8>) -> Result<ObjectId> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&data).map_err(|e| Error::Other(e.to_string()))?;
    let packed = z.finish().map_err(|e| Error::Other(e.to_string()))?;
    d.set("Filter", Object::Name(b"FlateDecode".to_vec()));
    Ok(doc.add_object(Stream::new(d, packed).with_compression(false)))
}

/// A JPEG without comments and metadata (EXIF, XMP, Photoshop).
pub fn strip_jpeg(data: &[u8]) -> Option<Vec<u8>> {
    if data.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut out = vec![0xFF, 0xD8];
    let mut i = 2;
    loop {
        if *data.get(i)? != 0xFF {
            return None;
        }
        let m = *data.get(i + 1)?;
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0xDA {
            // The picture itself, up to the end marker; nothing after it.
            let rest = &data[i..];
            let end = rest.windows(2).rposition(|w| w == [0xFF, 0xD9])?;
            out.extend(&rest[..end + 2]);
            return Some(out);
        }
        let len = u16::from_be_bytes([*data.get(i + 2)?, *data.get(i + 3)?]) as usize;
        let seg = data.get(i..i + 2 + len)?;
        // APP0 (JFIF), APP2 (color profile) and APP14 (Adobe) matter for color.
        let keep = !(0xE0..=0xEF).contains(&m) && m != 0xFE
            || m == 0xE0 && seg[4..].starts_with(b"JFIF")
            || m == 0xE2 && seg[4..].starts_with(b"ICC_PROFILE")
            || m == 0xEE;
        if keep {
            out.extend(seg);
        }
        i += 2 + len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_metadata_goes() {
        let mut j = encode_jpeg(&[128; 64], 8, 8, true).unwrap();
        let exif = b"\xFF\xE1\x00\x0AExif\0\0AB";
        j.splice(2..2, exif.iter().copied());
        j.extend(b"trailing secret");
        let clean = strip_jpeg(&j).unwrap();
        assert!(!clean.windows(4).any(|w| w == b"Exif"));
        assert!(!clean.windows(6).any(|w| w == b"secret"));
        assert!(clean.ends_with(&[0xFF, 0xD9]));
    }
}
