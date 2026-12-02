fn main() {
    // Windows: Roberto's own manifest (windows/roberto.manifest), with UTF-8 as the code page.
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("windows/roberto.manifest"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("tauri-build failed");
}
