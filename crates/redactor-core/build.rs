//! Links Tesseract where pages are read with it (src/ocr/tesseract.rs).
//!
//! Windows: the static libraries scripts/fetch-tesseract.sh builds into
//! vendor/tesseract/lib (or REDACTOR_TESSERACT). A Mac with the `tesseract`
//! feature: Homebrew's (`brew install tesseract`), for development.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=REDACTOR_TESSERACT");
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target == "windows" {
        windows();
    } else if std::env::var_os("CARGO_FEATURE_TESSERACT").is_some() {
        homebrew();
    }
}

fn windows() {
    let dir = std::env::var_os("REDACTOR_TESSERACT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/tesseract/lib"),
        PathBuf::from,
    );
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(entries) = std::fs::read_dir(&dir) else {
        if cfg!(windows) {
            panic!(
                "Tesseract isn't there: run scripts/fetch-tesseract.sh ({} is missing)",
                dir.display()
            );
        }
        // Checking from another system (cargo check --target …): nothing is linked.
        println!("cargo:warning=Tesseract isn't there; this build can't be linked.");
        return;
    };
    println!("cargo:rustc-link-search=native={}", dir.display());
    // The MSVC linker finds symbols in any order of libraries.
    let mut libs: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".lib").map(str::to_string))
        .collect();
    libs.sort();
    assert!(
        libs.iter().any(|l| l.starts_with("tesseract"))
            && libs.iter().any(|l| l.starts_with("leptonica")),
        "{} has no Tesseract: run scripts/fetch-tesseract.sh",
        dir.display()
    );
    for l in libs {
        println!("cargo:rustc-link-lib=static={l}");
    }
}

fn homebrew() {
    // Only Tesseract and Leptonica themselves; what they use comes with them.
    let out = Command::new("pkg-config")
        .args(["--libs-only-L", "tesseract", "lept"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .expect("the tesseract feature needs Homebrew's tesseract and pkg-config: brew install tesseract");
    for dir in String::from_utf8_lossy(&out.stdout).split_whitespace() {
        if let Some(d) = dir.strip_prefix("-L") {
            println!("cargo:rustc-link-search=native={d}");
        }
    }
    println!("cargo:rustc-link-lib=dylib=tesseract");
    println!("cargo:rustc-link-lib=dylib=leptonica");
}
