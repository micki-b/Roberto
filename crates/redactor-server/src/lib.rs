//! The window's files and the API behind it.
//!
//! The Mac app calls it directly ([`window`]), with no network at all. For
//! development it can listen on 127.0.0.1 ([`router`]): requests then need the
//! token given to the window at start, and a Host and Origin of this computer,
//! so neither websites nor other machines can talk to it.

pub mod app;
mod vault;

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State as Ax};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use redactor_core::detect::ai::LocalAi;
use redactor_core::geom::Rect;
pub use redactor_core::pdfium::Pdfium;
use redactor_core::session::{Settings, State};
use serde::Deserialize;

pub use app::App;

#[derive(rust_embed::RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Web;

const MAX_UPLOAD: usize = 512 * 1024 * 1024;

/// For the window's wording and keys.
const OS: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "mac"
} else {
    "other"
};

type Reply = Result<Response, (StatusCode, String)>;

fn bad(e: impl ToString) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, e.to_string())
}

fn missing() -> (StatusCode, String) {
    (StatusCode::NOT_FOUND, "Not found.".into())
}

fn done() -> Reply {
    Ok(StatusCode::NO_CONTENT.into_response())
}

// MARK: - Start

pub fn new_token() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("random numbers");
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// PDFium, with the language data for reading pages pointed out to the
/// engine (Windows). None if PDFium is missing.
pub fn engine() -> Option<Pdfium> {
    if let Some(d) = tessdata_dir() {
        redactor_core::ocr::use_data(&d);
    }
    Pdfium::load(&pdfium_dir()?).ok()
}

fn pdfium_dir() -> Option<PathBuf> {
    find(
        "REDACTOR_PDFIUM",
        &["", "../Frameworks"],
        "vendor/pdfium",
        &["libpdfium.dylib", "libpdfium.so", "pdfium.dll"],
    )
}

fn tessdata_dir() -> Option<PathBuf> {
    find("REDACTOR_TESSDATA", &["tessdata"], "vendor/tessdata", &["eng.traineddata"])
}

/// The first folder with one of `files`: the variable's, those `near` the
/// program, or in development the repository's `dev`.
fn find(var: &str, near: &[&str], dev: &str, files: &[&str]) -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os(var) {
        places.push(d.into());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        places.extend(near.iter().map(|n| dir.join(n)));
        // Development: from target/… up to the repository. Not a fixed path: it would be in the app.
        places.extend(dir.ancestors().take(4).map(|d| d.join(dev)));
    }
    places.into_iter().find(|p| files.iter().any(|n| p.join(n).is_file()))
}

/// Asks where to keep a result and writes it there; false if canceled.
pub type Saver = Arc<dyn Fn(String, Vec<u8>) -> Result<bool, String> + Send + Sync>;

/// For a browser on this Mac.
pub fn router(app: App, token: String) -> Router {
    routes(app, token, None).layer(middleware::from_fn(local_only))
}

/// For the app's own window, which hands requests over without a network.
pub fn window(app: App, token: String, saver: Saver) -> Router {
    routes(app, token, Some(saver))
}

fn routes(app: App, token: String, saver: Option<Saver>) -> Router {
    let in_app = saver.is_some();
    let mut api = Router::new()
        .route("/state", get(state))
        .route("/ai", get(ai))
        .route("/settings", put(settings))
        .route("/remember", put(remember))
        .route("/reset", post(reset))
        .route("/docs", post(add_doc))
        .route("/docs/{id}", delete(remove_doc))
        .route("/docs/{id}/password", post(password))
        .route("/docs/{id}/pages/{page}/image", get(page_image))
        .route("/docs/{id}/pages/{page}/picture", put(picture))
        .route("/scan", post(scan))
        .route("/matches/state", post(match_state))
        .route("/matches", post(add_area))
        .route("/matches/{id}", delete(remove_match))
        .route("/export", post(export))
        .route("/exports/{id}/file", get(export_file))
        .route("/exports/{id}/pages/{page}/image", get(export_image))
        .route("/exports/{id}/text", get(export_text))
        .route("/exports.zip", get(export_zip));
    if let Some(saver) = saver {
        let all = saver.clone();
        api = api
            .route(
                "/exports/{id}/save",
                post(move |Ax(app): Ax<App>, Path(id): Path<u64>| async move {
                    let (name, bytes) = one(&app, id)?;
                    keep(saver, name, bytes).await
                }),
            )
            .route(
                "/exports.zip/save",
                post(move |Ax(app): Ax<App>| async move {
                    keep(all, "redacted.zip".into(), zipped(&app)?).await
                }),
            );
    }
    let api = api
        .layer(DefaultBodyLimit::max(MAX_UPLOAD))
        .with_state(app);
    let guard_token = token.clone();
    let api = api.layer(middleware::from_fn(move |req: Request, next: Next| {
        let token = guard_token.clone();
        async move {
            let given = req
                .headers()
                .get("x-redactor-token")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if !same(given.as_bytes(), token.as_bytes()) {
                return (StatusCode::FORBIDDEN, "Reload the page.").into_response();
            }
            next.run(req).await
        }
    }));
    Router::new()
        .nest("/api", api)
        .fallback(move |uri: Uri| {
            let token = token.clone();
            async move { file(&uri, &token, in_app) }
        })
        .layer(middleware::from_fn(secured))
}

/// Compares without telling how much was right.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// Refuses other hosts' names (DNS rebinding) and other sites' requests.
async fn local_only(req: Request, next: Next) -> Response {
    let local = |authority: &str| {
        let host = authority.rsplit_once(':').map_or(authority, |(h, _)| h);
        matches!(host, "127.0.0.1" | "localhost")
    };
    let (host_ok, origin_ok) = {
        let header = |n: header::HeaderName| {
            req.headers()
                .get(n)
                .map(|v| v.to_str().unwrap_or("?").to_string())
        };
        (
            header(header::HOST).is_some_and(|h| local(&h)),
            header(header::ORIGIN).is_none_or(|o| o.strip_prefix("http://").is_some_and(local)),
        )
    };
    if !host_ok || !origin_ok {
        return (StatusCode::FORBIDDEN, "Only this computer may use Roberto.").into_response();
    }
    next.run(req).await
}

async fn secured(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    let mut set = |n: &'static str, v: &'static str| {
        h.insert(n, HeaderValue::from_static(v));
    };
    set("cache-control", "no-store");
    set("x-content-type-options", "nosniff");
    set("referrer-policy", "no-referrer");
    set("x-frame-options", "DENY");
    set("cross-origin-resource-policy", "same-origin");
    // The window can't talk to anything but this server.
    set(
        "content-security-policy",
        "default-src 'self'; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
    );
    res
}

fn file(uri: &Uri, token: &str, in_app: bool) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(f) = Web::get(path) else {
        if path == "index.html" {
            return "The window isn't built. Run: npm --prefix web run build".into_response();
        }
        return StatusCode::NOT_FOUND.into_response();
    };
    let kind = match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    };
    let body = if path == "index.html" {
        String::from_utf8_lossy(&f.data)
            .replace("__REDACTOR_TOKEN__", token)
            .replace("__REDACTOR_APP__", if in_app { "yes" } else { "no" })
            .replace("__REDACTOR_OS__", OS)
            .into_bytes()
    } else {
        f.data.into_owned()
    };
    ([(header::CONTENT_TYPE, kind)], body).into_response()
}

// MARK: - State and settings

async fn state(Ax(app): Ax<App>) -> Response {
    Json(app.snapshot()).into_response()
}

async fn ai(Ax(app): Ax<App>) -> Reply {
    let url = app.lock().settings.ai_url.clone();
    let models = tokio::task::spawn_blocking(move || {
        LocalAi::new(&url, None).and_then(|a| a.models())
    })
    .await
    .map_err(bad)?;
    Ok(Json(match models {
        Ok(m) => serde_json::json!({"ok": true, "models": m}),
        Err(e) => serde_json::json!({"ok": false, "models": [], "error": e.to_string()}),
    })
    .into_response())
}

async fn settings(Ax(app): Ax<App>, Json(s): Json<Settings>) -> Reply {
    app.set_settings(s).map_err(bad)?;
    done()
}

#[derive(Deserialize)]
struct On {
    on: bool,
}

async fn remember(Ax(app): Ax<App>, Json(b): Json<On>) -> Reply {
    app.remember(b.on).map_err(bad)?;
    done()
}

async fn reset(Ax(app): Ax<App>) -> Reply {
    app.reset();
    done()
}

// MARK: - Documents

#[derive(Deserialize)]
struct Name {
    name: String,
}

async fn add_doc(Ax(app): Ax<App>, Query(q): Query<Name>, body: Bytes) -> Reply {
    let id = app.add_document(q.name, body.to_vec());
    Ok(Json(serde_json::json!({"id": id})).into_response())
}

async fn remove_doc(Ax(app): Ax<App>, Path(id): Path<u64>) -> Reply {
    app.remove(id);
    done()
}

#[derive(Deserialize)]
struct Password {
    password: String,
}

async fn password(Ax(app): Ax<App>, Path(id): Path<u64>, Json(b): Json<Password>) -> Reply {
    app.open(id, Some(b.password));
    done()
}

#[derive(Deserialize)]
struct Scale {
    scale: Option<f64>,
}

async fn page_image(
    Ax(app): Ax<App>,
    Path((id, page)): Path<(u64, usize)>,
    Query(q): Query<Scale>,
) -> Reply {
    let doc = app
        .lock()
        .entry(id)
        .and_then(|e| e.doc.clone())
        .ok_or_else(missing)?;
    image(move |s| doc.doc.render(page, s, 4000), q.scale).await
}

async fn image(
    render: impl FnOnce(f64) -> redactor_core::error::Result<redactor_core::pdfium::Bitmap>
    + Send
    + 'static,
    scale: Option<f64>,
) -> Reply {
    let scale = scale.unwrap_or(2.).clamp(0.1, 4.);
    let png = tokio::task::spawn_blocking(move || render(scale).and_then(|b| b.png()))
        .await
        .map_err(bad)?
        .map_err(bad)?;
    Ok(([(header::CONTENT_TYPE, "image/png")], png).into_response())
}

async fn picture(
    Ax(app): Ax<App>,
    Path((id, page)): Path<(u64, usize)>,
    Json(b): Json<On>,
) -> Reply {
    app.set_picture(id, page, b.on);
    done()
}

// MARK: - Matches

async fn scan(Ax(app): Ax<App>) -> Reply {
    app.scan().map_err(bad)?;
    done()
}

#[derive(Deserialize)]
struct States {
    ids: Vec<u64>,
    state: State,
}

async fn match_state(Ax(app): Ax<App>, Json(b): Json<States>) -> Reply {
    app.set_states(&b.ids, b.state);
    done()
}

#[derive(Deserialize)]
struct Area {
    doc: u64,
    page: usize,
    rect: Rect,
}

async fn add_area(Ax(app): Ax<App>, Json(b): Json<Area>) -> Reply {
    let id = app.add_area(b.doc, b.page, b.rect).map_err(bad)?;
    Ok(Json(serde_json::json!({"id": id})).into_response())
}

async fn remove_match(Ax(app): Ax<App>, Path(id): Path<u64>) -> Reply {
    app.remove_match(id);
    done()
}

// MARK: - Results

async fn export(Ax(app): Ax<App>) -> Reply {
    app.export().map_err(bad)?;
    done()
}

fn download(bytes: Vec<u8>, kind: &'static str, name: String) -> Response {
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    if let Ok(v) = format!("attachment; filename=\"{name}\"").parse() {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    (h, bytes).into_response()
}

/// A checked result. Its name isn't the original's, which often contains one.
fn one(app: &App, id: u64) -> Result<(String, Vec<u8>), (StatusCode, String)> {
    let all = app.good_exports();
    let n = all.iter().position(|e| e.0 == id).ok_or((
        StatusCode::CONFLICT,
        "This file didn't pass its checks or is out of date.".to_string(),
    ))?;
    Ok((format!("redacted-{}.pdf", n + 1), all[n].1.to_vec()))
}

fn zipped(app: &App) -> Result<Vec<u8>, (StatusCode, String)> {
    let all = app.good_exports();
    if all.is_empty() {
        return Err((StatusCode::CONFLICT, "There is nothing to save.".into()));
    }
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options: zip::write::SimpleFileOptions =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (n, (_, b)) in all.iter().enumerate() {
        z.start_file(format!("redacted-{}.pdf", n + 1), options)
            .map_err(bad)?;
        z.write_all(b).map_err(bad)?;
    }
    Ok(z.finish().map_err(bad)?.into_inner())
}

async fn keep(saver: Saver, name: String, bytes: Vec<u8>) -> Reply {
    tokio::task::spawn_blocking(move || saver(name, bytes))
        .await
        .map_err(bad)?
        .map_err(bad)?;
    done()
}

async fn export_file(Ax(app): Ax<App>, Path(id): Path<u64>) -> Reply {
    let (name, bytes) = one(&app, id)?;
    Ok(download(bytes, "application/pdf", name))
}

async fn export_zip(Ax(app): Ax<App>) -> Reply {
    Ok(download(zipped(&app)?, "application/zip", "redacted.zip".into()))
}

async fn export_image(
    Ax(app): Ax<App>,
    Path((id, page)): Path<(u64, usize)>,
    Query(q): Query<Scale>,
) -> Reply {
    let doc = app
        .lock()
        .exports
        .get(&id)
        .and_then(|e| e.doc.clone())
        .ok_or_else(missing)?;
    image(move |s| doc.render(page, s, 4000), q.scale).await
}

async fn export_text(Ax(app): Ax<App>, Path(id): Path<u64>) -> Reply {
    let text = app
        .lock()
        .exports
        .get(&id)
        .map(|e| e.text.clone())
        .ok_or_else(missing)?;
    Ok(Json(text).into_response())
}

#[cfg(test)]
mod tests {
    #[test]
    fn tokens() {
        assert_ne!(super::new_token(), super::new_token());
        assert!(super::same(b"abc", b"abc"));
        assert!(!super::same(b"abc", b"abd") && !super::same(b"", b"a"));
    }
}
