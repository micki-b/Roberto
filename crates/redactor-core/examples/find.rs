//! What is found in a PDF: cargo run --release --example find -- file.pdf
//! Prints document text; for made-up files only.
use redactor_core::{detect, pdfium::Pdfium, session::{Document, Settings, scan}};
fn main() {
    let vendor = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor");
    redactor_core::ocr::use_data(&vendor.join("tessdata"));
    let pdfium = Pdfium::load(&vendor.join("pdfium")).expect("scripts/fetch-pdfium.sh");
    let file = std::env::args().nth(1).expect("a file");
    let doc = Document::open("x", &std::fs::read(file).unwrap(), None, &pdfium, &mut |_, _| {}).unwrap();
    for p in &doc.pages {
        println!("{}", p.text.reading());
        for f in detect::labels::find(&p.text, &|_| true) {
            println!("  box {:?} {:?} unsure={}", f.kind, f.text, f.unsure);
        }
    }
    for (_, page, f) in scan(&[(1, &doc)], &Settings::default(), &mut |_, _, _| {}).unwrap() {
        println!("page {} {:?} {:?} | {}", page + 1, f.kind, f.text, f.why);
    }
}
