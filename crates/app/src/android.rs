//! Android paths, asset extract, and the activity entry.
//!
//! User content lives in the app's external files dir so a file manager
//! or USB copy can drop MUGEN games in without root:
//!
//! ```text
//! Android/data/dev.rugen.app/files/rugen/
//!   games/   chars/   stages/   themes/
//! ```
//!
//! Bundled `motif/` and `data/` are copied from the APK assets into
//! internal storage on first launch.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(target_os = "android")]
use rugen_content::Library;

/// Package id, also the folder under `Android/data/`.
#[cfg(target_os = "android")]
pub const PACKAGE: &str = "dev.rugen.app";

static ROOT: OnceLock<PathBuf> = OnceLock::new();
#[cfg(target_os = "android")]
static ASSETS: OnceLock<PathBuf> = OnceLock::new();

/// Remember the content root and the extracted assets dir.
#[cfg(target_os = "android")]
pub fn set_paths(root: PathBuf, assets: PathBuf) {
    let _ = ROOT.set(root);
    let _ = ASSETS.set(assets);
}

/// App-accessible content root (`…/files/rugen`).
pub fn content_root() -> Option<&'static Path> {
    ROOT.get().map(PathBuf::as_path)
}

/// Extracted `motif/` + `data/` (internal storage).
#[cfg(target_os = "android")]
pub fn assets_root() -> Option<&'static Path> {
    ASSETS.get().map(PathBuf::as_path)
}

/// Library for the Android activity: content on external files, assets
/// extracted beside the binary's private dir.
#[cfg(target_os = "android")]
pub fn library() -> Library {
    let root = content_root()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let assets = assets_root()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.clone());
    for d in ["chars", "stages", "themes", "games"] {
        let _ = std::fs::create_dir_all(root.join(d));
    }
    Library::open_at(root, assets)
}

/// Write a short README the first time so the folder is obvious in a
/// file manager.
#[cfg(target_os = "android")]
pub fn write_readme(root: &Path) {
    let path = root.join("README.txt");
    if path.exists() {
        return;
    }
    let text = format!(
        "rugen on Android\n\n\
         Copy full MUGEN games into games/<name>/ with chars/, stages/ and data/.\n\
         Single fighters go in chars/, stages in stages/.\n\n\
         This folder:\n  {}\n",
        root.display()
    );
    let _ = std::fs::write(path, text);
}

#[cfg(target_os = "android")]
pub fn extract_assets(app: &winit::platform::android::activity::AndroidApp, dest: &Path) {
    use std::io::Read;
    let manager = app.asset_manager();
    let marker = dest.join(".extracted");
    if marker.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(dest);
    if let Err(e) = extract_dir(&manager, "", dest) {
        log::warn!("android assets: {e}");
        return;
    }
    let _ = std::fs::write(marker, b"ok");

    fn asset_name(path: &str) -> std::ffi::CString {
        std::ffi::CString::new(path).unwrap_or_else(|_| std::ffi::CString::new("").unwrap())
    }

    fn extract_dir(
        manager: &ndk::asset::AssetManager,
        prefix: &str,
        dest: &Path,
    ) -> std::io::Result<()> {
        let Some(dir) = manager.open_dir(&asset_name(prefix)) else {
            return Ok(());
        };
        for name in dir {
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let rel = if prefix.is_empty() {
                name.to_string()
            } else {
                format!("{prefix}/{name}")
            };
            if manager.open_dir(&asset_name(&rel)).is_some() {
                std::fs::create_dir_all(dest.join(&rel))?;
                extract_dir(manager, &rel, dest)?;
            } else if let Some(mut asset) = manager.open(&asset_name(&rel)) {
                let mut buf = Vec::new();
                asset.read_to_end(&mut buf)?;
                if let Some(parent) = dest.join(&rel).parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(dest.join(&rel), buf)?;
            }
        }
        Ok(())
    }
}

/// Android activity entry. winit needs the `AndroidApp` on the event loop.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("rugen"),
    );
    let internal = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/data/dev.rugen.app/files"));
    let external = app.external_data_path().unwrap_or_else(|| internal.clone());
    let assets = internal.join("assets");
    extract_assets(&app, &assets);
    let root = external.join("rugen");
    let _ = std::fs::create_dir_all(&root);
    write_readme(&root);
    set_paths(root, assets);
    log::info!(
        "android {PACKAGE}: content {} assets {}",
        content_root().unwrap().display(),
        assets_root().unwrap().display()
    );

    let lib = library();
    let config = crate::config::Config::load(&lib.root);
    crate::update::launch(&lib, &config, &[]);
    let harness = crate::game::Harness::default();
    let mut shell = crate::game::Shell::new(
        config,
        lib,
        crate::game::Transition::Title,
        false,
        harness,
        None,
    );
    if let Err(e) = shell.run_android(app) {
        log::error!("android: {e:#}");
    }
}
