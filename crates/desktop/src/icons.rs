//! Settings-only icon lookup. Never launch an executable to obtain its icon.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use compute_platform::catalog;
use image::{ImageEncoder, codecs::png::PngEncoder};
use std::path::Path;

#[cfg(target_os = "linux")]
fn source(path: &Path) -> PathBuf {
    use std::{
        collections::BTreeMap,
        time::{Duration, Instant},
    };
    // Desktop entries, unlike ELF binaries, carry the application's themed icon.
    type Sources = (Instant, BTreeMap<PathBuf, PathBuf>);
    static SOURCES: Mutex<Option<Sources>> = Mutex::new(None);
    let mut cache = SOURCES.lock().unwrap_or_else(|e| e.into_inner());
    if cache
        .as_ref()
        .is_none_or(|(when, _)| when.elapsed() > Duration::from_secs(60))
    {
        *cache = Some((Instant::now(), catalog::inventory::sources()));
    }
    cache
        .as_ref()
        .and_then(|(_, map)| map.get(path))
        .cloned()
        .unwrap_or_else(|| path.to_owned())
}
#[cfg(not(target_os = "linux"))]
fn source(path: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Some(bundle) = path
        .ancestors()
        .find(|p| p.extension().is_some_and(|v| v == "app"))
    {
        return bundle.to_owned();
    }
    path.to_owned()
}

fn icon(path: &Path) -> Option<String> {
    let file = catalog::canonical(path)?;
    let icon = file_icon_provider::get_file_icon(source(&file), 48).ok()?;
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            &icon.pixels,
            icon.width,
            icon.height,
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

#[tauri::command]
pub(super) async fn app_icon(path: PathBuf) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || icon(&path))
        .await
        .ok()
        .flatten()
}

#[cfg(all(test, windows))]
#[test]
fn icon_from_executable() {
    assert!(
        icon(&std::env::current_exe().unwrap())
            .is_some_and(|url| url.starts_with("data:image/png;base64,iVBOR"))
    );
    assert!(icon(Path::new("missing.exe")).is_none());
}
