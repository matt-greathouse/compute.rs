use std::{env, fs, path::PathBuf};

fn main() {
    // Bake the unpacked builds into the app, including portable installations.
    // A Rust-only checkout can still run workspace tests without Node.
    let mut source = String::new();
    for family in ["chromium", "firefox"] {
        let folder = format!("../../extension/dist/{family}");
        println!("cargo:rerun-if-changed={folder}");
        let mut entries = String::new();
        if std::path::Path::new(&folder).join("manifest.json").exists() {
            for file in [
                "manifest.json",
                "background.js",
                "popup.html",
                "popup.js",
                "32x32.png",
                "64x64.png",
                "128x128.png",
            ] {
                entries.push_str(&format!("({file:?},include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"),\"/{folder}/{file}\"))),\n"));
            }
        }
        source.push_str(&format!(
            "const {}: &[(&str,&[u8])] = &[{entries}];\n",
            family.to_uppercase()
        ));
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("extensions.rs"),
        source,
    )
    .unwrap();
    tauri_build::build()
}
