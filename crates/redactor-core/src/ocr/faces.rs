//! Faces, with the face detector that is part of Windows (local).

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::FaceAnalysis::FaceDetector;
use windows::Security::Cryptography::CryptographicBuffer;

use crate::error::{Error, Result, unsupported};
use crate::geom::Rect;
use crate::pdfium::Bitmap;

/// Faces, as fractions of the picture, origin top-left.
pub fn find(bitmap: &Bitmap) -> Result<Vec<Rect>> {
    if !FaceDetector::IsSupported().map_err(failed)? {
        // Windows N editions without the Media Feature Pack.
        return unsupported(
            "Looking for faces needs Windows' media features (the Media Feature Pack on Windows N).",
        );
    }
    let (w, h) = (bitmap.width, bitmap.height);
    let gray = bitmap.gray();
    let size = |n: u32| {
        i32::try_from(n)
            .map_err(|_| Error::Other("Looking for faces failed: the picture is too large.".into()))
    };
    let buffer = CryptographicBuffer::CreateFromByteArray(&gray).map_err(failed)?;
    let picture =
        SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Gray8, size(w)?, size(h)?)
            .map_err(failed)?;
    // Its smallest face is small enough: at 200 dpi, an ID card's photo is about 100 pixels.
    let detector = FaceDetector::CreateAsync()
        .map_err(failed)?
        .join()
        .map_err(failed)?;
    let faces = detector
        .DetectFacesAsync(&picture)
        .map_err(failed)?
        .join()
        .map_err(failed)?;
    let mut out = Vec::new();
    for i in 0..faces.Size().map_err(failed)? {
        let b = faces.GetAt(i).map_err(failed)?.FaceBox().map_err(failed)?;
        out.push(Rect::new(
            f64::from(b.X) / f64::from(w),
            f64::from(b.Y) / f64::from(h),
            f64::from(b.X + b.Width) / f64::from(w),
            f64::from(b.Y + b.Height) / f64::from(h),
        ));
    }
    Ok(out)
}

fn failed(e: windows::core::Error) -> Error {
    Error::Other(format!("Looking for faces failed: {}", e.message()))
}
