//! Reading a rendered page: words, bar codes and faces. All local.
//!
//! Mac: Apple Vision. Windows: Tesseract for words, rxing for bar codes and
//! Windows' own face detector. With the `tesseract` feature a Mac uses
//! Tesseract and rxing too (Vision still finds faces), to work on them there.

use crate::error::Result;
use crate::geom::Rect;
use crate::pdfium::Bitmap;

#[cfg(any(windows, all(target_os = "macos", feature = "tesseract")))]
mod codes;
#[cfg(windows)]
mod faces;
#[cfg(any(windows, all(target_os = "macos", feature = "tesseract")))]
mod tesseract;

/// Pages are read at this resolution.
pub const PPI: u32 = 200;

/// Positions are fractions of the picture, origin top-left.
#[derive(Debug, Clone)]
pub struct Word {
    pub text: String,
    pub rect: Rect,
    /// Read with little confidence: what is found in it needs a look.
    pub doubt: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Seen {
    pub words: Vec<Word>,
    pub barcodes: Vec<Rect>,
    pub faces: Vec<Rect>,
}

/// Where Tesseract's language data is, where pages are read with it. Set
/// once, at start; without it, scanned pages can't be read there.
pub fn use_data(dir: &std::path::Path) {
    #[cfg(any(windows, all(target_os = "macos", feature = "tesseract")))]
    tesseract::use_data(dir);
    let _ = dir;
}

/// The languages scanned pages can be read in besides English, where the
/// person picks one (Tesseract): its name there and the language's. Empty
/// where pages are read in all languages at once (Vision).
pub fn languages() -> Vec<(&'static str, &'static str)> {
    #[cfg(any(windows, all(target_os = "macos", feature = "tesseract")))]
    return tesseract::languages().into_iter().filter(|l| l.0 != "eng").collect();
    #[cfg(not(any(windows, all(target_os = "macos", feature = "tesseract"))))]
    Vec::new()
}

/// The one read besides English unless the person picks: the system's
/// language if shipped ("eng": none). None where there is no choice.
pub fn default_language() -> Option<&'static str> {
    #[cfg(any(windows, all(target_os = "macos", feature = "tesseract")))]
    return Some(tesseract::default_language());
    #[cfg(not(any(windows, all(target_os = "macos", feature = "tesseract"))))]
    None
}

/// Pages read from now on are read in English and `language` (one of
/// [`languages`], "eng" for English only, None for the default).
pub fn read_in(language: Option<&str>) {
    #[cfg(any(windows, all(target_os = "macos", feature = "tesseract")))]
    tesseract::read_in(language);
    let _ = language;
}

pub fn available() -> bool {
    cfg!(any(target_os = "macos", windows))
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn look(_: &Bitmap, _: bool) -> Result<Seen> {
    crate::error::unsupported("reading scanned pages needs macOS or Windows")
}

/// Looks for bar codes and, if `full`, also words and faces.
#[cfg(all(target_os = "macos", not(feature = "tesseract")))]
pub fn look(bitmap: &Bitmap, full: bool) -> Result<Seen> {
    vision::look(&bitmap.png()?, vision::Want { codes: true, words: full, faces: full })
}

/// Looks for bar codes and, if `full`, also words and faces.
#[cfg(any(windows, all(target_os = "macos", feature = "tesseract")))]
pub fn look(bitmap: &Bitmap, full: bool) -> Result<Seen> {
    let mut seen = Seen {
        barcodes: codes::find(bitmap)?,
        ..Seen::default()
    };
    if full {
        seen.words = tesseract::words(bitmap, PPI)?;
        seen.faces = faces(bitmap)?;
    }
    Ok(seen)
}

#[cfg(windows)]
fn faces(bitmap: &Bitmap) -> Result<Vec<Rect>> {
    faces::find(bitmap)
}

#[cfg(all(target_os = "macos", feature = "tesseract"))]
fn faces(bitmap: &Bitmap) -> Result<Vec<Rect>> {
    let want = vision::Want { codes: false, words: false, faces: true };
    Ok(vision::look(&bitmap.png()?, want)?.faces)
}

#[cfg(target_os = "macos")]
mod vision {
    use objc2::AnyThread;
    use objc2::rc::autoreleasepool;
    use objc2_core_foundation::CGRect;
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSRange};
    use objc2_vision::{
        VNDetectBarcodesRequest, VNDetectFaceRectanglesRequest, VNImageRequestHandler,
        VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
    };

    use super::{Seen, Word};
    use crate::error::{Error, Result};
    use crate::geom::Rect;

    fn rect(r: CGRect) -> Rect {
        Rect::new(
            r.origin.x,
            1. - r.origin.y - r.size.height,
            r.origin.x + r.size.width,
            1. - r.origin.y,
        )
    }

    pub struct Want {
        pub codes: bool,
        pub words: bool,
        pub faces: bool,
    }

    pub fn look(png: &[u8], want: Want) -> Result<Seen> {
        autoreleasepool(|_| {
            let data = NSData::with_bytes(png);
            let handler = VNImageRequestHandler::initWithData_options(
                VNImageRequestHandler::alloc(),
                &data,
                &NSDictionary::new(),
            );
            let text = VNRecognizeTextRequest::new();
            text.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            // Names and numbers must be read as they are, not corrected.
            text.setUsesLanguageCorrection(false);
            // SAFETY: plain object creation.
            let (codes, faces) = unsafe {
                (
                    VNDetectBarcodesRequest::new(),
                    VNDetectFaceRectanglesRequest::new(),
                )
            };
            let all: [(bool, &VNRequest); 3] = [(want.codes, &codes), (want.words, &text), (want.faces, &faces)];
            let requests: Vec<&VNRequest> = all.iter().filter(|r| r.0).map(|r| r.1).collect();
            handler
                .performRequests_error(&NSArray::from_slice(&requests))
                .map_err(|e| Error::Other(format!("Reading the page failed: {e}")))?;

            let mut seen = Seen::default();
            // SAFETY: read after the request finished.
            if let Some(found) = unsafe { codes.results() } {
                for o in found.to_vec() {
                    // SAFETY: plain property read on a valid observation.
                    seen.barcodes.push(rect(unsafe { o.boundingBox() }));
                }
            }
            // Requests not made have no results.
            // SAFETY: as above.
            if let Some(found) = unsafe { faces.results() } {
                for o in found.to_vec() {
                    // SAFETY: as above.
                    seen.faces.push(rect(unsafe { o.boundingBox() }));
                }
            }
            if let Some(found) = text.results() {
                for o in found.to_vec() {
                    let candidates = o.topCandidates(1);
                    let Some(t) = candidates.firstObject() else {
                        continue;
                    };
                    let line = t.string().to_string();
                    for (start, word) in split_words(&line) {
                        // Vision ranges count UTF-16 units.
                        let loc = line[..start].encode_utf16().count();
                        let len = word.encode_utf16().count();
                        // SAFETY: the range lies within the candidate's string.
                        let Ok(b) =
                            (unsafe { t.boundingBoxForRange_error(NSRange::new(loc, len)) })
                        else {
                            continue;
                        };
                        // SAFETY: plain property read on a valid observation.
                        let r = rect(unsafe { b.boundingBox() });
                        seen.words.push(Word {
                            text: word.to_string(),
                            rect: r,
                            doubt: false,
                        });
                    }
                }
            }
            Ok(seen)
        })
    }

    fn split_words(line: &str) -> Vec<(usize, &str)> {
        let mut out = Vec::new();
        let mut start = None;
        for (i, c) in line.char_indices() {
            match (c.is_whitespace(), start) {
                (true, Some(s)) => {
                    out.push((s, &line[s..i]));
                    start = None;
                }
                (false, None) => start = Some(i),
                _ => {}
            }
        }
        if let Some(s) = start {
            out.push((s, &line[s..]));
        }
        out
    }
}
