fn main() {
    // Windows: Roberto's own manifest, with UTF-8 as the code page.
    let manifest = include_str!("windows/roberto.manifest");
    // Copied into the resource file line by line, after a space: a declaration
    // there makes Windows refuse to start the program, other letters may change.
    assert!(
        manifest.is_ascii() && !manifest.contains("<?xml") && !manifest.contains('\''),
        "windows/roberto.manifest: no XML declaration, apostrophes or letters outside ASCII"
    );
    let windows = tauri_build::WindowsAttributes::new().app_manifest(manifest);
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("tauri-build failed");
}
