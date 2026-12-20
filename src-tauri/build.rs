fn main() {
    // Keep third-party notices with the portable executable as a Windows resource.
    let notices = concat!(env!("CARGO_MANIFEST_DIR"), "/THIRD-PARTY-NOTICES.txt");
    println!("cargo:rerun-if-changed={notices}");
    let path = notices.replace('\\', "/");
    let windows = tauri_build::WindowsAttributes::new()
        .append_rc_content(format!(r#"101 RCDATA "{path}""#));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("Sumi Windows resources");
}
