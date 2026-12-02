//! Roberto, the app: one window on the same API the development server has.
//! The window's requests are handed over inside the process
//! (`roberto://localhost`; `http://roberto.localhost` in WebView2), so nothing
//! listens on the network.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod support;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Response, StatusCode};
use http_body_util::BodyExt;
use redactor_server::{App, Saver, engine, new_token, window};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tower::ServiceExt;

/// WebView2 gives the app's own scheme this address.
#[cfg(windows)]
const HOME: &str = "http://roberto.localhost/";
#[cfg(not(windows))]
const HOME: &str = "roberto://localhost/";
const QUIT: &str = "quit";
const HELP: &str = "help";
const SUPPORT: &str = "support";
const ABOUT: &str = "about";

fn main() {
    // The state needs the dialogs, and they need the app: filled in at setup.
    let service: Arc<std::sync::OnceLock<axum::Router>> = Arc::default();
    let serve = service.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("roberto", move |_, request, responder| {
            #[cfg(debug_assertions)]
            if let Some(r) = drive::answer(&request) {
                return responder.respond(r);
            }
            let Some(router) = serve.get().cloned() else {
                return responder.respond(failed());
            };
            tauri::async_runtime::spawn(async move {
                let answer = match router.oneshot(request.map(Body::from)).await {
                    Ok(r) => {
                        let (parts, body) = r.into_parts();
                        match body.collect().await {
                            Ok(b) => Response::from_parts(parts, b.to_bytes().to_vec()),
                            Err(_) => failed(),
                        }
                    }
                    Err(never) => match never {},
                };
                responder.respond(answer);
            });
        })
        .menu(menu)
        .on_menu_event(|app, e| {
            if e.id() == QUIT {
                leave(app);
            } else if e.id() == ABOUT {
                support::about(app);
            } else if e.id() == SUPPORT {
                support::open();
            } else if e.id() == HELP
                && let Some(w) = app.get_webview_window("main")
            {
                let _ = w.set_focus();
                let _ = w.eval("window.dispatchEvent(new Event('roberto-help'))");
            }
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                leave(w.app_handle());
            }
        })
        .setup(move |app| {
            let Some(pdfium) = engine() else {
                return Err("Roberto is incomplete: PDFium is missing.".into());
            };
            let state = App::new(pdfium);
            app.manage(state.clone());
            let _ = service.set(window(state, new_token(), saver(app.handle().clone())));
            let w = WebviewWindowBuilder::new(app, "main", WebviewUrl::CustomProtocol(HOME.parse()?))
                .title("Roberto")
                .inner_size(1360., 860.)
                .min_inner_size(900., 560.)
                // Files are dropped on the page itself.
                .disable_drag_drop_handler()
                // The window stays on Roberto's page. The support link there opens
                // in the browser; no other address does.
                .on_navigation(|u| {
                    if u.as_str() == support::URL {
                        support::open();
                    }
                    u.as_str().starts_with(HOME)
                });
            // The page draws the title bar (Start over is in it).
            #[cfg(target_os = "macos")]
            let w = w
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
            #[cfg(debug_assertions)]
            let w = drive::script(w);
            w.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Roberto can't start");
}

fn failed() -> Response<Vec<u8>> {
    let mut r = Response::new(Vec::new());
    *r.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
    r
}

// MARK: - Saving and quitting

fn saver(app: AppHandle) -> Saver {
    Arc::new(move |name, bytes| {
        #[cfg(debug_assertions)]
        if let Some(dir) = std::env::var_os("ROBERTO_SAVE_DIR") {
            let f = std::path::PathBuf::from(dir).join(name);
            return std::fs::write(f, bytes).map(|()| true).map_err(|e| e.to_string());
        }
        let Some(to) = app.dialog().file().set_file_name(name).blocking_save_file() else {
            return Ok(false);
        };
        let to = to.into_path().map_err(|e| e.to_string())?;
        std::fs::write(to, bytes)
            .map(|()| true)
            .map_err(|e| format!("The file couldn't be saved: {}.", e.kind()))
    })
}

/// Open documents and decisions are in memory only.
fn leave(app: &AppHandle) {
    let open = app.state::<App>().lock().docs.len();
    if open == 0 {
        return app.exit(0);
    }
    let handle = app.clone();
    let verb = if cfg!(windows) { "Close" } else { "Quit" };
    app.dialog()
        .message("Open documents and what you decided about them aren't kept. Results you saved stay.")
        .title(format!("{verb} Roberto?"))
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(verb.into(), "Cancel".into()))
        .show(move |yes| {
            if yes {
                handle.exit(0);
            }
        });
}

/// Windows: File and Help. WebView2 handles cutting, copying and pasting
/// itself, and the title bar has the window's buttons.
#[cfg(windows)]
fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let line = || PredefinedMenuItem::separator(app);
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                "&File",
                true,
                &[&MenuItem::with_id(app, QUIT, "E&xit", true, None::<&str>)?],
            )?,
            &Submenu::with_items(
                app,
                "&Help",
                true,
                &[
                    &MenuItem::with_id(app, HELP, "Roberto &Help", true, Some("F1"))?,
                    &MenuItem::with_id(app, SUPPORT, "Roberto &Support", true, None::<&str>)?,
                    &line()?,
                    &MenuItem::with_id(app, ABOUT, "&About Roberto", true, None::<&str>)?,
                ],
            )?,
        ],
    )
}

#[cfg(not(windows))]
fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let line = || PredefinedMenuItem::separator(app);
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                "Roberto",
                true,
                &[
                    &MenuItem::with_id(app, ABOUT, "About Roberto", true, None::<&str>)?,
                    &line()?,
                    &PredefinedMenuItem::hide(app, None)?,
                    &PredefinedMenuItem::hide_others(app, None)?,
                    &PredefinedMenuItem::show_all(app, None)?,
                    &line()?,
                    &MenuItem::with_id(app, QUIT, "Quit Roberto", true, Some("CmdOrCtrl+Q"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &PredefinedMenuItem::undo(app, None)?,
                    &PredefinedMenuItem::redo(app, None)?,
                    &line()?,
                    &PredefinedMenuItem::cut(app, None)?,
                    &PredefinedMenuItem::copy(app, None)?,
                    &PredefinedMenuItem::paste(app, None)?,
                    &PredefinedMenuItem::select_all(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Window",
                true,
                &[
                    &PredefinedMenuItem::minimize(app, None)?,
                    &PredefinedMenuItem::maximize(app, Some("Zoom"))?,
                    &PredefinedMenuItem::fullscreen(app, None)?,
                    &line()?,
                    &PredefinedMenuItem::close_window(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Help",
                true,
                &[
                    &MenuItem::with_id(app, HELP, "Roberto Help", true, Some("CmdOrCtrl+Shift+/"))?,
                    &MenuItem::with_id(app, SUPPORT, "Roberto Support", true, None::<&str>)?,
                ],
            )?,
        ],
    )
}

// MARK: - Automatic tests (development builds only)

/// ROBERTO_SCRIPT runs in the window; it can POST to /__log and read files
/// from ROBERTO_FILES at /__file/….
#[cfg(debug_assertions)]
mod drive {
    use axum::http::{Request, Response};
    use tauri::{Manager, Runtime, WebviewWindowBuilder};

    pub fn answer(r: &Request<Vec<u8>>) -> Option<Response<Vec<u8>>> {
        std::env::var_os("ROBERTO_SCRIPT")?;
        let path = r.uri().path();
        if path == "/__log" {
            println!("{}", String::from_utf8_lossy(r.body()));
            return Some(Response::new(Vec::new()));
        }
        let name = path.strip_prefix("/__file/")?;
        let dir = std::path::PathBuf::from(std::env::var_os("ROBERTO_FILES")?);
        Some(Response::new(std::fs::read(dir.join(name)).ok()?))
    }

    pub fn script<'a, R: Runtime, M: Manager<R>>(
        w: WebviewWindowBuilder<'a, R, M>,
    ) -> WebviewWindowBuilder<'a, R, M> {
        match std::env::var_os("ROBERTO_SCRIPT").and_then(|f| std::fs::read_to_string(f).ok()) {
            Some(js) => w.initialization_script(js),
            None => w,
        }
    }
}
