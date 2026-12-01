//! Apple Vision: words, bar codes and faces in a rendered page. All local.

use crate::error::Result;
use crate::geom::Rect;
use crate::pdfium::Bitmap;

/// Positions are fractions of the picture, origin top-left.
#[derive(Debug, Clone)]
pub struct Word {
    pub text: String,
    pub rect: Rect,
}

#[derive(Debug, Clone, Default)]
pub struct Seen {
    pub words: Vec<Word>,
    pub barcodes: Vec<Rect>,
    pub faces: Vec<Rect>,
}

pub fn available() -> bool {
    cfg!(target_os = "macos")
}

#[cfg(not(target_os = "macos"))]
pub fn look(_: &Bitmap, _: bool) -> Result<Seen> {
    crate::error::unsupported("reading scanned pages needs macOS for now")
}

/// Looks for bar codes and, if `full`, also words and faces.
#[cfg(target_os = "macos")]
pub fn look(bitmap: &Bitmap, full: bool) -> Result<Seen> {
    vision::look(&bitmap.png()?, full)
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

    pub fn look(png: &[u8], full: bool) -> Result<Seen> {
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
            let mut requests: Vec<&VNRequest> = vec![&codes];
            if full {
                requests.push(&text);
                requests.push(&faces);
            }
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
            if !full {
                return Ok(seen);
            }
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
