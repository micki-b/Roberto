//! Words in a rendered page, with Tesseract (linked by build.rs). The page's
//! pixels are handed over in memory; nothing is written anywhere.
//!
//! Language data (`*.traineddata`, from tessdata_best) is where [`use_data`]
//! says. English is always read, and the system's language if it is one of
//! those shipped.

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_float, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::Word;
use crate::error::{Error, Result, unsupported};
use crate::geom::Rect;
use crate::pdfium::Bitmap;

/// Words read with less confidence (0–100) need a look.
const SURE: f32 = 80.;

/// The languages shipped, as Tesseract names them, with their ISO 639-1 codes.
const LANGUAGES: [(&str, &str); 7] = [
    ("eng", "en"),
    ("deu", "de"),
    ("fra", "fr"),
    ("spa", "es"),
    ("ita", "it"),
    ("por", "pt"),
    ("nld", "nl"),
];

// MARK: - The C API (tesseract/capi.h)

#[repr(C)]
struct TessBaseAPI(c_void);
#[repr(C)]
struct TessResultIterator(c_void);
#[repr(C)]
struct TessPageIterator(c_void);

const OEM_LSTM_ONLY: c_int = 1;
/// Text anywhere, in no particular order: forms are mostly that.
const PSM_SPARSE_TEXT: c_int = 11;
const RIL_WORD: c_int = 3;

unsafe extern "C" {
    fn TessBaseAPICreate() -> *mut TessBaseAPI;
    fn TessBaseAPIDelete(api: *mut TessBaseAPI);
    fn TessBaseAPIEnd(api: *mut TessBaseAPI);
    #[allow(clippy::too_many_arguments)]
    fn TessBaseAPIInit4(
        api: *mut TessBaseAPI,
        datapath: *const c_char,
        language: *const c_char,
        mode: c_int,
        configs: *mut *mut c_char,
        configs_size: c_int,
        vars_vec: *mut *mut c_char,
        vars_values: *mut *mut c_char,
        vars_vec_size: usize,
        set_only_non_debug_params: c_int,
    ) -> c_int;
    fn TessBaseAPISetPageSegMode(api: *mut TessBaseAPI, mode: c_int);
    fn TessBaseAPISetImage(
        api: *mut TessBaseAPI,
        data: *const u8,
        width: c_int,
        height: c_int,
        bytes_per_pixel: c_int,
        bytes_per_line: c_int,
    );
    fn TessBaseAPISetSourceResolution(api: *mut TessBaseAPI, ppi: c_int);
    fn TessBaseAPIRecognize(api: *mut TessBaseAPI, monitor: *mut c_void) -> c_int;
    fn TessBaseAPIClear(api: *mut TessBaseAPI);
    fn TessBaseAPIGetIterator(api: *mut TessBaseAPI) -> *mut TessResultIterator;
    fn TessResultIteratorDelete(it: *mut TessResultIterator);
    fn TessResultIteratorNext(it: *mut TessResultIterator, level: c_int) -> c_int;
    fn TessResultIteratorGetUTF8Text(it: *const TessResultIterator, level: c_int) -> *mut c_char;
    fn TessResultIteratorConfidence(it: *const TessResultIterator, level: c_int) -> c_float;
    fn TessResultIteratorGetPageIteratorConst(
        it: *const TessResultIterator,
    ) -> *const TessPageIterator;
    fn TessPageIteratorBoundingBox(
        it: *const TessPageIterator,
        level: c_int,
        left: *mut c_int,
        top: *mut c_int,
        right: *mut c_int,
        bottom: *mut c_int,
    ) -> c_int;
    fn TessDeleteText(text: *const c_char);
}

/// One Tesseract, set up for some languages; kept for the thread, as setting
/// it up reads the language data.
struct Api {
    ptr: *mut TessBaseAPI,
    languages: String,
}

impl Drop for Api {
    fn drop(&mut self) {
        // SAFETY: made by TessBaseAPICreate, ended and deleted once.
        unsafe {
            TessBaseAPIEnd(self.ptr);
            TessBaseAPIDelete(self.ptr);
        }
    }
}

thread_local! {
    static API: RefCell<Option<Api>> = const { RefCell::new(None) };
}

fn failed(what: &str) -> Error {
    Error::Other(format!("Reading the page failed: {what}."))
}

// MARK: - Reading

/// The page's words, with where they are as fractions of the picture.
pub fn words(bitmap: &Bitmap, ppi: u32) -> Result<Vec<Word>> {
    let (w, h) = (to_int(bitmap.width)?, to_int(bitmap.height)?);
    if bitmap.pixels.len() != bitmap.width as usize * bitmap.height as usize * 3 {
        return Err(failed("the picture is incomplete"));
    }
    let (dir, languages) = data()?;
    API.with_borrow_mut(|slot| {
        if slot.as_ref().is_none_or(|a| a.languages != languages) {
            *slot = None;
            *slot = Some(start(&dir, &languages)?);
        }
        let api = slot.as_ref().expect("set above").ptr;
        // SAFETY: the pixels outlive the recognition, which ends with Clear.
        unsafe {
            TessBaseAPISetImage(api, bitmap.pixels.as_ptr(), w, h, 3, w * 3);
            TessBaseAPISetSourceResolution(api, to_int(ppi)?);
        }
        let read = collect(api, f64::from(bitmap.width), f64::from(bitmap.height));
        // SAFETY: as above.
        unsafe { TessBaseAPIClear(api) };
        read
    })
}

fn to_int(n: u32) -> Result<c_int> {
    c_int::try_from(n).map_err(|_| failed("the picture is too large"))
}

fn start(dir: &Path, languages: &str) -> Result<Api> {
    let path = dir
        .to_str()
        .and_then(|p| CString::new(p).ok())
        .ok_or_else(|| failed("the language data's folder has a name Tesseract can't use"))?;
    let langs = CString::new(languages).map_err(|_| failed("bad language"))?;
    // Read what is printed, not what a dictionary expects (as with Vision),
    // and send Tesseract's messages nowhere.
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let vars = [
        ("load_system_dawg", "0"),
        ("load_freq_dawg", "0"),
        ("debug_file", null),
    ];
    let names: Vec<CString> = vars
        .iter()
        .map(|v| CString::new(v.0).expect("plain"))
        .collect();
    let values: Vec<CString> = vars
        .iter()
        .map(|v| CString::new(v.1).expect("plain"))
        .collect();
    let mut names: Vec<*mut c_char> = names.iter().map(|s| s.as_ptr().cast_mut()).collect();
    let mut values: Vec<*mut c_char> = values.iter().map(|s| s.as_ptr().cast_mut()).collect();
    // SAFETY: the strings live until Init returns; Tesseract copies them.
    let api = Api {
        ptr: unsafe { TessBaseAPICreate() },
        languages: languages.into(),
    };
    if api.ptr.is_null() {
        return Err(failed("Tesseract didn't start"));
    }
    // SAFETY: as above; the arrays have `vars.len()` entries.
    let status = unsafe {
        TessBaseAPIInit4(
            api.ptr,
            path.as_ptr(),
            langs.as_ptr(),
            OEM_LSTM_ONLY,
            std::ptr::null_mut(),
            0,
            names.as_mut_ptr(),
            values.as_mut_ptr(),
            vars.len(),
            0,
        )
    };
    if status != 0 {
        return unsupported(
            "Reading scanned pages needs Tesseract's language data, which can't be loaded. Reinstalling Roberto may help.",
        );
    }
    // SAFETY: a started Tesseract.
    unsafe { TessBaseAPISetPageSegMode(api.ptr, PSM_SPARSE_TEXT) };
    Ok(api)
}

fn collect(api: *mut TessBaseAPI, width: f64, height: f64) -> Result<Vec<Word>> {
    // SAFETY: a started Tesseract with a picture set.
    if unsafe { TessBaseAPIRecognize(api, std::ptr::null_mut()) } != 0 {
        return Err(failed("Tesseract couldn't read it"));
    }
    let mut out = Vec::new();
    // SAFETY: after a successful recognition; deleted below.
    let it = unsafe { TessBaseAPIGetIterator(api) };
    if it.is_null() {
        // Nothing to read.
        return Ok(out);
    }
    loop {
        // SAFETY: a valid iterator; the text is copied and then freed.
        let text = unsafe {
            let t = TessResultIteratorGetUTF8Text(it, RIL_WORD);
            if t.is_null() {
                None
            } else {
                let s = CStr::from_ptr(t).to_string_lossy().into_owned();
                TessDeleteText(t);
                Some(s)
            }
        };
        let (mut l, mut t, mut r, mut b) = (0, 0, 0, 0);
        // SAFETY: a valid iterator and places to write to.
        let placed = unsafe {
            let page = TessResultIteratorGetPageIteratorConst(it);
            TessPageIteratorBoundingBox(page, RIL_WORD, &mut l, &mut t, &mut r, &mut b) != 0
        };
        // SAFETY: a valid iterator.
        let confidence = unsafe { TessResultIteratorConfidence(it, RIL_WORD) };
        if let Some(text) = text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
            && placed
        {
            out.push(Word {
                text,
                rect: Rect::new(
                    f64::from(l) / width,
                    f64::from(t) / height,
                    f64::from(r) / width,
                    f64::from(b) / height,
                ),
                doubt: confidence < SURE,
            });
        }
        // SAFETY: a valid iterator.
        if unsafe { TessResultIteratorNext(it, RIL_WORD) } == 0 {
            break;
        }
    }
    // SAFETY: made by GetIterator, deleted once.
    unsafe { TessResultIteratorDelete(it) };
    Ok(out)
}

// MARK: - Language data

static DATA: OnceLock<PathBuf> = OnceLock::new();

pub fn use_data(dir: &Path) {
    let _ = DATA.set(dir.to_path_buf());
}

/// The folder with the language data, and the languages to read ("eng+deu").
fn data() -> Result<(PathBuf, String)> {
    let Some(dir) = DATA
        .get()
        .filter(|d| d.join("eng.traineddata").is_file())
        .cloned()
    else {
        return unsupported(
            "Reading scanned pages needs Tesseract's language data, which is missing. Reinstalling Roberto may help.",
        );
    };
    let mut languages = vec!["eng"];
    if let Some(lang) = system_language()
        && let Some((name, _)) = LANGUAGES.iter().find(|(_, code)| *code == lang)
        && *name != "eng"
    {
        // Shipped, so it must be there.
        if !dir.join(format!("{name}.traineddata")).is_file() {
            return unsupported(
                "Reading scanned pages needs Tesseract's language data, which is incomplete. Reinstalling Roberto may help.",
            );
        }
        languages.push(name);
    }
    Ok((dir, languages.join("+")))
}

/// The two-letter code of the system's language.
#[cfg(windows)]
fn system_language() -> Option<String> {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    // SAFETY: the buffer is as long as the call is told.
    let n = unsafe { GetUserDefaultLocaleName(&mut buf) };
    let name = String::from_utf16_lossy(&buf[..usize::try_from(n).ok()?.checked_sub(1)?]);
    Some(name.split('-').next()?.to_lowercase())
}

/// A Mac with the `tesseract` feature: English only, as in the tests.
#[cfg(not(windows))]
fn system_language() -> Option<String> {
    None
}
