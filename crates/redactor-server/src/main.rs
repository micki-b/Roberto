//! Serves the window to a browser on this Mac, for development.

use std::net::{Ipv4Addr, SocketAddr};

use redactor_server::{App, Pdfium, new_token, pdfium_dir, router};

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("REDACTOR_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(4517);
    let token = std::env::var("REDACTOR_TOKEN")
        .ok()
        .filter(|t| t.len() >= 32)
        .unwrap_or_else(new_token);
    let pdfium = match pdfium_dir().and_then(|d| Pdfium::load(&d).ok()) {
        Some(p) => p,
        None => {
            eprintln!("PDFium is missing. Run scripts/fetch-pdfium.sh first.");
            std::process::exit(1);
        }
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Port {port} can't be used: {e}");
            std::process::exit(1);
        }
    };
    println!("Roberto: http://127.0.0.1:{port}");
    let service = router(App::new(pdfium), token);
    if let Err(e) = axum::serve(listener, service).await {
        eprintln!("{e}");
    }
}
