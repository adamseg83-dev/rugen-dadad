//! Android paths, asset extract, and the activity entry.
//!
//! Game files live in a folder the player can open in a file manager.
//! The first launch asks whether that folder is on internal storage or
//! on the SD card:
//!
//! ```text
//! /storage/emulated/0/rugen/     internal storage
//! /storage/<id>/rugen/           SD card
//!   games/   chars/   stages/   themes/
//! ```
//!
//! Put each full MUGEN game in `games/<name>/`. The choice is remembered
//! in the app's private files. Bundled `motif/` and `data/` are copied
//! from the APK assets into that private storage. Newer Android does not
//! let a file manager open `Android/data`, so games are not stored there.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[cfg(target_os = "android")]
use rugen_content::Library;

/// Package id.
#[cfg(target_os = "android")]
pub const PACKAGE: &str = "dev.rugen.app";

/// Shared internal storage root the player can browse.
pub const INTERNAL_ROOT: &str = "/storage/emulated/0/rugen";

static ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);
#[cfg(target_os = "android")]
static ASSETS: Mutex<Option<PathBuf>> = Mutex::new(None);
static PRIVATE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Where the player asked to keep games.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Volume {
    Internal,
    Sd,
}

impl Volume {
    fn as_str(self) -> &'static str {
        match self {
            Self::Internal => "internal",
            Self::Sd => "sd",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "internal" => Some(Self::Internal),
            "sd" => Some(Self::Sd),
            _ => None,
        }
    }
}

/// What the storage screen is waiting for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// First launch, or the player opened GAME FOLDER.
    Pick { can_cancel: bool },
    /// The chosen folder is not writable until all-files access is on.
    NeedAccess { volume: Volume },
    /// SD CARD was tapped and no removable volume is mounted.
    NoSd,
}

static ASK: Mutex<Option<Ask>> = Mutex::new(None);

/// Remember the content root and the extracted assets dir.
#[cfg(target_os = "android")]
pub fn set_paths(root: PathBuf, assets: PathBuf) {
    *ROOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(root);
    *ASSETS.lock().unwrap_or_else(|e| e.into_inner()) = Some(assets);
}

fn set_root(root: PathBuf) {
    *ROOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(root);
}

/// Folder that holds `games/`, `chars/` and `stages/`.
pub fn content_root() -> Option<PathBuf> {
    ROOT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Extracted `motif/` + `data/` (private storage).
#[cfg(target_os = "android")]
pub fn assets_root() -> Option<PathBuf> {
    ASSETS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn private_dir() -> Option<PathBuf> {
    PRIVATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Library for the Android activity: games on the chosen shared folder,
/// assets extracted beside the app's private dir.
#[cfg(target_os = "android")]
pub fn library() -> Library {
    let root = content_root().unwrap_or_else(|| PathBuf::from("."));
    let assets = assets_root().unwrap_or_else(|| root.clone());
    for d in ["chars", "stages", "themes", "games"] {
        let _ = std::fs::create_dir_all(root.join(d));
    }
    Library::open_at(root, assets)
}

/// True when the player still has to pick a folder, or the saved folder
/// cannot be written.
pub fn needs_choice() -> bool {
    ASK.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

pub fn ask() -> Option<Ask> {
    ASK.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_ask(ask: Option<Ask>) {
    *ASK.lock().unwrap_or_else(|e| e.into_inner()) = ask;
}

/// Open the storage screen again. `can_cancel` is set when a folder is
/// already in use.
pub fn reopen_choice() {
    set_ask(Some(Ask::Pick {
        can_cancel: content_root().is_some_and(|p| p.join("games").is_dir()),
    }));
}

/// Internal storage path, always offered.
pub fn internal_root() -> PathBuf {
    PathBuf::from(INTERNAL_ROOT)
}

/// Removable volume under `/storage`, if one is mounted.
///
/// `names` are the entries of `/storage`. `emulated` and `self` are the
/// shared internal volume, not an SD card.
pub fn sd_root_from_names(names: &[String]) -> Option<PathBuf> {
    names.iter().find(|n| is_sd_name(n)).map(|n| sd_root(n))
}

fn is_sd_name(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty()
        && !n.starts_with('.')
        && !n.eq_ignore_ascii_case("emulated")
        && !n.eq_ignore_ascii_case("self")
}

fn sd_root(id: &str) -> PathBuf {
    PathBuf::from(format!("/storage/{id}/rugen"))
}

/// SD card `rugen` folder, from `/storage` and from app external dirs.
pub fn sd_root_now() -> Option<PathBuf> {
    let mut names = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/storage") {
        for e in rd.flatten() {
            names.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    if let Some(root) = sd_root_from_names(&names) {
        return Some(root);
    }
    #[cfg(target_os = "android")]
    {
        return sd_root_from_app_dirs();
    }
    #[cfg(not(target_os = "android"))]
    None
}

/// `/storage/<id>/Android/data/<pkg>/files` → `/storage/<id>/rugen`.
#[cfg(any(test, target_os = "android"))]
pub fn shared_root_from_app_dir(app_dir: &Path) -> Option<PathBuf> {
    let text = app_dir.to_string_lossy().replace('\\', "/");
    let marker = "/Android/data/";
    let (volume, _) = text.split_once(marker)?;
    if volume.is_empty() || volume.ends_with("/emulated/0") || volume.ends_with("/emulated") {
        return None;
    }
    Some(PathBuf::from(format!("{volume}/rugen")))
}

pub fn root_for(volume: Volume) -> Option<PathBuf> {
    match volume {
        Volume::Internal => Some(internal_root()),
        Volume::Sd => sd_root_now(),
    }
}

/// Create `games/`, `chars/`, `stages/`, `themes/` and a README, then
/// check that the folder is writable.
pub fn prepare_root(root: &Path) -> std::io::Result<()> {
    for d in ["games", "chars", "stages", "themes"] {
        std::fs::create_dir_all(root.join(d))?;
    }
    write_readme(root);
    let probe = root.join(".rugen-write");
    std::fs::write(&probe, b"ok")?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// Write a short README the first time so the folder is obvious in a
/// file manager. Rewritten when the text is missing the games hint.
pub fn write_readme(root: &Path) {
    let path = root.join("README.txt");
    let text = format!(
        "rugen\n\n\
         Put each full MUGEN game in its own folder under games/.\n\
         Example: games/kof/chars, games/kof/stages, games/kof/data.\n\
         There is no limit on how many games you add.\n\n\
         Single fighters go in chars/. Single stages go in stages/.\n\n\
         The app already includes the screenpack and built-in stages.\n\
         It does not include characters. Add your own fighters.\n\n\
         This folder:\n  {}\n\
         Games folder:\n  {}\n",
        root.display(),
        root.join("games").display()
    );
    let stale = std::fs::read_to_string(&path)
        .map(|old| !old.contains("games/"))
        .unwrap_or(true);
    if stale {
        let _ = std::fs::write(path, text);
    }
}

fn choice_path() -> Option<PathBuf> {
    private_dir().map(|p| p.join("storage-choice.txt"))
}

pub fn load_choice() -> Option<Volume> {
    let path = choice_path()?;
    let text = std::fs::read_to_string(path).ok()?;
    Volume::parse(&text)
}

fn save_choice(volume: Volume) {
    if let Some(path) = choice_path() {
        let _ = std::fs::write(path, volume.as_str());
    }
}

/// Apply a volume the player picked. On success the content root moves
/// and the ask screen closes.
pub fn choose(volume: Volume) -> Result<PathBuf, Ask> {
    let Some(root) = root_for(volume) else {
        let ask = Ask::NoSd;
        set_ask(Some(ask.clone()));
        return Err(ask);
    };
    match prepare_root(&root) {
        Ok(()) => {
            save_choice(volume);
            set_root(root.clone());
            set_ask(None);
            log::info!("android content {}", root.display());
            Ok(root)
        }
        Err(e) => {
            log::warn!("android content {}: {e}", root.display());
            request_shared_access();
            let ask = Ask::NeedAccess { volume };
            set_ask(Some(ask.clone()));
            Err(ask)
        }
    }
}

/// After the player returns from the system permission screen, try the
/// folder again.
pub fn retry_pending() -> Option<PathBuf> {
    let volume = match ask() {
        Some(Ask::NeedAccess { volume }) => volume,
        _ => return None,
    };
    choose(volume).ok()
}

pub fn cancel_choice() {
    if matches!(ask(), Some(Ask::Pick { can_cancel: true })) {
        set_ask(None);
    } else if matches!(ask(), Some(Ask::NoSd | Ask::NeedAccess { .. })) {
        set_ask(Some(Ask::Pick {
            can_cancel: load_choice().is_some(),
        }));
    }
}

/// Start-up: private dir, saved choice, or ask.
#[cfg(target_os = "android")]
pub fn boot_storage(private: PathBuf, assets: PathBuf) {
    *PRIVATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(private.clone());
    *ASSETS.lock().unwrap_or_else(|e| e.into_inner()) = Some(assets.clone());
    if let Some(volume) = load_choice()
        && let Some(root) = root_for(volume)
        && prepare_root(&root).is_ok()
    {
        set_paths(root, assets);
        set_ask(None);
        return;
    }
    // Temporary private folder so the engine can start. Games are not
    // stored here; the ask screen runs before the launcher.
    let pending = private.join("pending");
    let _ = std::fs::create_dir_all(pending.join("games"));
    set_paths(pending, assets);
    set_ask(Some(Ask::Pick { can_cancel: false }));
}

#[cfg(target_os = "android")]
static VM: Mutex<Option<usize>> = Mutex::new(None);
#[cfg(target_os = "android")]
static ACTIVITY: Mutex<Option<usize>> = Mutex::new(None);

#[cfg(target_os = "android")]
pub fn remember_android(app: &winit::platform::android::activity::AndroidApp) {
    *VM.lock().unwrap_or_else(|e| e.into_inner()) = Some(app.vm_as_ptr() as usize);
    *ACTIVITY.lock().unwrap_or_else(|e| e.into_inner()) = Some(app.activity_as_ptr() as usize);
}

#[cfg(target_os = "android")]
fn sd_root_from_app_dirs() -> Option<PathBuf> {
    for dir in external_files_dirs() {
        if let Some(root) = shared_root_from_app_dir(&dir) {
            return Some(root);
        }
    }
    None
}

/// Ask for the permission that lets the app write the shared folder.
pub fn request_shared_access() {
    #[cfg(target_os = "android")]
    {
        if let Err(e) = jni_request_access() {
            log::warn!("android storage permission: {e}");
        }
    }
}

#[cfg(target_os = "android")]
#[allow(unsafe_code)]
fn with_jni<T>(
    f: impl FnOnce(&mut jni::JNIEnv, jni::objects::JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let vm = VM
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ok_or_else(|| "no java vm".to_string())?;
    let activity = ACTIVITY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .ok_or_else(|| "no activity".to_string())?;
    let vm = unsafe { jni::JavaVM::from_raw(vm as *mut _) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let activity = unsafe { jni::objects::JObject::from_raw(activity as *mut _) };
    let out = f(&mut env, activity).map_err(|e| e.to_string());
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    out
}

#[cfg(target_os = "android")]
fn jni_request_access() -> Result<(), String> {
    let sdk = winit::platform::android::activity::AndroidApp::sdk_version();
    with_jni(|env, activity| {
        if sdk >= 30 {
            let managed = env
                .call_static_method(
                    "android/os/Environment",
                    "isExternalStorageManager",
                    "()Z",
                    &[],
                )?
                .z()?;
            if managed {
                return Ok(());
            }
            start_all_files_settings(env, activity)?;
            return Ok(());
        }
        let perm = env.new_string("android.permission.WRITE_EXTERNAL_STORAGE")?;
        let class = env.find_class("java/lang/String")?;
        let arr = env.new_object_array(1, class, perm)?;
        env.call_method(
            activity,
            "requestPermissions",
            "([Ljava/lang/String;I)V",
            &[
                jni::objects::JValue::Object(&arr),
                jni::objects::JValue::Int(7),
            ],
        )?;
        Ok(())
    })
}

#[cfg(target_os = "android")]
fn start_all_files_settings(
    env: &mut jni::JNIEnv,
    activity: jni::objects::JObject,
) -> jni::errors::Result<()> {
    let action = env.new_string("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION")?;
    let intent = env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[jni::objects::JValue::Object(&action)],
    )?;
    let uri_text = env.new_string(format!("package:{PACKAGE}"))?;
    let uri = env
        .call_static_method(
            "android/net/Uri",
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[jni::objects::JValue::Object(&uri_text)],
        )?
        .l()?;
    env.call_method(
        &intent,
        "setData",
        "(Landroid/net/Uri;)Landroid/content/Intent;",
        &[jni::objects::JValue::Object(&uri)],
    )?;
    env.call_method(
        activity,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[jni::objects::JValue::Object(&intent)],
    )?;
    Ok(())
}

#[cfg(target_os = "android")]
fn external_files_dirs() -> Vec<PathBuf> {
    with_jni(|env, activity| {
        let null = jni::objects::JObject::null();
        let arr = env
            .call_method(
                activity,
                "getExternalFilesDirs",
                "(Ljava/lang/String;)[Ljava/io/File;",
                &[jni::objects::JValue::Object(&null)],
            )?
            .l()?;
        let arr = jni::objects::JObjectArray::from(arr);
        let n = env.get_array_length(&arr)?;
        let mut out = Vec::new();
        for i in 0..n {
            let file = env.get_object_array_element(&arr, i)?;
            if file.is_null() {
                continue;
            }
            let path = env
                .call_method(&file, "getAbsolutePath", "()Ljava/lang/String;", &[])?
                .l()?;
            let path: String = env.get_string((&path).into())?.into();
            out.push(PathBuf::from(path));
        }
        Ok(out)
    })
    .unwrap_or_default()
}

/// Storage ask screen: two volumes, then the games-folder hint.
pub fn draw_ask(r: &mut rugen_render::Renderer, cam: &rugen_render::Camera, ww: f32, wh: f32) {
    let Some(ask) = ask() else {
        return;
    };
    let full = AskRect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
    paint(r, cam, ww, wh, full, [0.06, 0.05, 0.05, 0.96], "");
    paint(
        r,
        cam,
        ww,
        wh,
        AskRect {
            x: 0.08,
            y: 0.06,
            w: 0.84,
            h: 0.12,
        },
        [0.12, 0.10, 0.09, 1.0],
        "WHERE TO STORE GAMES",
    );
    paint(
        r,
        cam,
        ww,
        wh,
        AskRect {
            x: 0.08,
            y: 0.20,
            w: 0.84,
            h: 0.10,
        },
        [0.10, 0.09, 0.08, 1.0],
        "SCREENPACK AND STAGES ARE INCLUDED",
    );
    paint(
        r,
        cam,
        ww,
        wh,
        AskRect {
            x: 0.08,
            y: 0.31,
            w: 0.84,
            h: 0.08,
        },
        [0.10, 0.09, 0.08, 1.0],
        "FIGHTERS ARE NOT  ADD YOUR OWN",
    );
    match ask {
        Ask::Pick { can_cancel } => {
            paint(
                r,
                cam,
                ww,
                wh,
                AskRect {
                    x: 0.10,
                    y: 0.44,
                    w: 0.80,
                    h: 0.14,
                },
                [0.18, 0.42, 0.28, 1.0],
                "INTERNAL STORAGE",
            );
            let sd = if sd_root_now().is_some() {
                "SD CARD"
            } else {
                "SD CARD  NONE"
            };
            paint(
                r,
                cam,
                ww,
                wh,
                AskRect {
                    x: 0.10,
                    y: 0.62,
                    w: 0.80,
                    h: 0.14,
                },
                [0.20, 0.28, 0.46, 1.0],
                sd,
            );
            if can_cancel {
                paint(
                    r,
                    cam,
                    ww,
                    wh,
                    AskRect {
                        x: 0.35,
                        y: 0.82,
                        w: 0.30,
                        h: 0.10,
                    },
                    [0.28, 0.16, 0.16, 1.0],
                    "BACK",
                );
            }
        }
        Ask::NeedAccess { .. } => {
            paint(
                r,
                cam,
                ww,
                wh,
                AskRect {
                    x: 0.08,
                    y: 0.44,
                    w: 0.84,
                    h: 0.16,
                },
                [0.42, 0.28, 0.12, 1.0],
                "ALLOW ALL FILES ACCESS",
            );
            paint(
                r,
                cam,
                ww,
                wh,
                AskRect {
                    x: 0.10,
                    y: 0.66,
                    w: 0.80,
                    h: 0.12,
                },
                [0.18, 0.42, 0.28, 1.0],
                "TRY AGAIN",
            );
            paint(
                r,
                cam,
                ww,
                wh,
                AskRect {
                    x: 0.35,
                    y: 0.82,
                    w: 0.30,
                    h: 0.10,
                },
                [0.28, 0.16, 0.16, 1.0],
                "BACK",
            );
        }
        Ask::NoSd => {
            paint(
                r,
                cam,
                ww,
                wh,
                AskRect {
                    x: 0.08,
                    y: 0.48,
                    w: 0.84,
                    h: 0.16,
                },
                [0.42, 0.22, 0.16, 1.0],
                "NO SD CARD FOUND",
            );
            paint(
                r,
                cam,
                ww,
                wh,
                AskRect {
                    x: 0.35,
                    y: 0.72,
                    w: 0.30,
                    h: 0.10,
                },
                [0.28, 0.16, 0.16, 1.0],
                "BACK",
            );
        }
    }
}

/// Tap on the ask screen. Returns the new content root when a folder is ready.
pub fn tap_ask(x: f32, y: f32, ww: f32, wh: f32) -> Option<PathBuf> {
    let ask = ask()?;
    let nx = x / ww.max(1.0);
    let ny = y / wh.max(1.0);
    let hit =
        |x0: f32, y0: f32, w: f32, h: f32| nx >= x0 && nx <= x0 + w && ny >= y0 && ny <= y0 + h;
    match ask {
        Ask::Pick { can_cancel } => {
            if hit(0.10, 0.44, 0.80, 0.14) {
                return choose(Volume::Internal).ok();
            }
            if hit(0.10, 0.62, 0.80, 0.14) {
                return choose(Volume::Sd).ok();
            }
            if can_cancel && hit(0.35, 0.82, 0.30, 0.10) {
                cancel_choice();
            }
        }
        Ask::NeedAccess { volume } => {
            if hit(0.08, 0.44, 0.84, 0.16) {
                request_shared_access();
            }
            if hit(0.10, 0.66, 0.80, 0.12) {
                return choose(volume).ok();
            }
            if hit(0.35, 0.82, 0.30, 0.10) {
                cancel_choice();
            }
        }
        Ask::NoSd => {
            if hit(0.35, 0.72, 0.30, 0.10) {
                cancel_choice();
            }
        }
    }
    None
}

struct AskRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn paint(
    r: &mut rugen_render::Renderer,
    cam: &rugen_render::Camera,
    ww: f32,
    wh: f32,
    rect: AskRect,
    color: [f32; 4],
    label: &str,
) {
    let AskRect { x, y, w, h } = rect;
    let (x0, y0) = crate::touch::window_to_logical(cam, ww, wh, x * ww, y * wh);
    let (x1, y1) = crate::touch::window_to_logical(cam, ww, wh, (x + w) * ww, (y + h) * wh);
    let min = [x0.min(x1), y0.min(y1)];
    let max = [x0.max(x1), y0.max(y1)];
    r.rect(min, max, color);
    if label.is_empty() {
        return;
    }
    let ink = if color[0] + color[1] + color[2] < 1.2 {
        [0.95, 0.95, 0.97, 0.96]
    } else {
        [0.05, 0.05, 0.07, 0.95]
    };
    crate::touch::draw_label(r, label, min, max, ink);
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

/// Paths used before `AndroidApp` can name the real directories.
#[cfg(target_os = "android")]
const EARLY_LOGS: [&str; 3] = [
    "/storage/emulated/0/Android/data/dev.rugen.app/files/rugen/startup.log",
    "/data/user/0/dev.rugen.app/files/rugen/startup.log",
    "/data/data/dev.rugen.app/files/rugen/startup.log",
];

/// Runs when the native library is loaded, before `android_main`.
/// A failed load never reaches here; a successful load leaves this line
/// in the startup log even if the activity dies immediately afterwards.
#[cfg(target_os = "android")]
extern "C" fn log_library_loaded() {
    early_log("librugen.so loaded");
}

#[cfg(target_os = "android")]
#[used]
#[allow(unsafe_code)]
#[unsafe(link_section = ".init_array")]
static LIBRARY_LOADED: extern "C" fn() = log_library_loaded;

/// Write one line to the startup log and to logcat. Safe before the logger exists.
#[cfg(target_os = "android")]
fn early_log(line: &str) {
    #[allow(unsafe_code)]
    unsafe {
        let tag = std::ffi::CString::new("rugen").unwrap_or_default();
        let text = std::ffi::CString::new(line).unwrap_or_default();
        // 4 = ANDROID_LOG_INFO
        let _ = __android_log_write(4, tag.as_ptr(), text.as_ptr());
    }
    for path in EARLY_LOGS {
        append_log_path(Path::new(path), line);
    }
}

#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(
        prio: i32,
        tag: *const std::ffi::c_char,
        text: *const std::ffi::c_char,
    ) -> i32;
}

/// Append one line to the startup log. Safe to call before the logger exists.
pub fn note(line: &str) {
    #[cfg(target_os = "android")]
    {
        log::info!("{line}");
        append_log(line);
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = line;
    }
}

/// Full-screen startup error. The activity stays open so the text can be read.
pub fn draw_fatal(
    r: &mut rugen_render::Renderer,
    cam: &rugen_render::Camera,
    ww: f32,
    wh: f32,
    msg: &str,
) {
    let full = AskRect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
    paint(r, cam, ww, wh, full, [0.08, 0.04, 0.04, 0.96], "");
    let mut y = 0.18;
    paint(
        r,
        cam,
        ww,
        wh,
        AskRect {
            x: 0.08,
            y,
            w: 0.84,
            h: 0.08,
        },
        [0.45, 0.12, 0.10, 0.95],
        "RUGEN COULD NOT START",
    );
    y += 0.12;
    for line in wrap_fatal(msg) {
        paint(
            r,
            cam,
            ww,
            wh,
            AskRect {
                x: 0.08,
                y,
                w: 0.84,
                h: 0.07,
            },
            [0.16, 0.10, 0.10, 0.92],
            &line,
        );
        y += 0.08;
        if y > 0.78 {
            break;
        }
    }
    paint(
        r,
        cam,
        ww,
        wh,
        AskRect {
            x: 0.08,
            y: 0.84,
            w: 0.84,
            h: 0.08,
        },
        [0.12, 0.12, 0.14, 0.92],
        "SEE STARTUP.LOG IN APP FILES",
    );
}

fn wrap_fatal(msg: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for raw in msg.lines() {
        let mut rest = raw.trim();
        if rest.is_empty() {
            continue;
        }
        while !rest.is_empty() {
            let take = rest
                .char_indices()
                .nth(36)
                .map(|(i, _)| i)
                .unwrap_or(rest.len());
            let (head, tail) = rest.split_at(take);
            lines.push(head.trim().to_string());
            rest = tail.trim_start();
        }
    }
    lines
}

#[cfg(target_os = "android")]
static LOG_PATHS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

#[cfg(target_os = "android")]
fn append_log(line: &str) {
    let paths = LOG_PATHS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if paths.is_empty() {
        early_log(line);
        return;
    }
    for path in paths {
        append_log_path(&path, line);
    }
}

#[cfg(target_os = "android")]
fn append_log_path(path: &Path, line: &str) {
    use std::io::Write;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{stamp} {line}");
        let _ = f.flush();
    }
}

/// Log file the player can open without a PC, plus the private copy.
#[cfg(target_os = "android")]
fn start_log(app: &winit::platform::android::activity::AndroidApp) {
    let mut paths = Vec::new();
    if let Some(ext) = app.external_data_path() {
        paths.push(ext.join("rugen").join("startup.log"));
    }
    if let Some(private) = app.internal_data_path() {
        paths.push(private.join("rugen").join("startup.log"));
    }
    if paths.is_empty() {
        paths.push(PathBuf::from(
            "/storage/emulated/0/Android/data/dev.rugen.app/files/rugen/startup.log",
        ));
    }
    *LOG_PATHS.lock().unwrap_or_else(|e| e.into_inner()) = paths;
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("panic: {info}");
        log::error!("{msg}");
        append_log(&msg);
        previous(info);
    }));
    note("startup log ready");
}

/// Android activity entry. winit needs the `AndroidApp` on the event loop.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    // First line after native entry, before logger, storage, audio or the GPU.
    early_log("android_main entered");
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("rugen"),
    );
    start_log(&app);
    note("android_main");
    let app_for_error = app.clone();
    let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_activity(app)));
    let message = match started {
        Ok(Ok(())) => return,
        Ok(Err(e)) => format!("{e:#}"),
        Err(payload) => panic_message(payload),
    };
    note(&format!("startup failed: {message}"));
    if let Err(e) = show_fatal(app_for_error, &message) {
        note(&format!("could not show the error screen: {e:#}"));
    }
}

#[cfg(target_os = "android")]
fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "startup panicked".into()
    }
}

#[cfg(target_os = "android")]
fn run_activity(app: winit::platform::android::activity::AndroidApp) -> anyhow::Result<()> {
    remember_android(&app);
    let private = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/data/dev.rugen.app/files"));
    note(&format!("private {}", private.display()));
    let assets = private.join("assets");
    extract_assets(&app, &assets);
    note("assets extracted");
    boot_storage(private, assets.clone());
    note(&format!(
        "content {} assets {}",
        content_root().unwrap_or_default().display(),
        assets_root().unwrap_or_default().display()
    ));

    let lib = library();
    let config = crate::config::Config::load(&lib.root);
    crate::update::launch(&lib, &config, &[]);
    note("opening the shell");
    let harness = crate::game::Harness::default();
    let mut shell = crate::game::Shell::new(
        config,
        lib,
        crate::game::Transition::Title,
        false,
        harness,
        None,
    );
    note("shell ready");
    shell.run_android(app)?;
    note("event loop ended");
    Ok(())
}

/// Keep the activity alive and draw the startup error.
#[cfg(target_os = "android")]
fn show_fatal(
    app: winit::platform::android::activity::AndroidApp,
    message: &str,
) -> anyhow::Result<()> {
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::platform::android::EventLoopBuilderExtAndroid;
    use winit::window::WindowId;

    struct Fatal {
        message: String,
        gpu: Option<crate::gpu::Gpu>,
    }
    impl ApplicationHandler for Fatal {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.gpu.is_some() {
                return;
            }
            match crate::gpu::Gpu::create(
                event_loop,
                (1280, 720),
                true,
                rugen_render::Presentation::Vsync,
            ) {
                Ok(g) => {
                    g.window.request_redraw();
                    self.gpu = Some(g);
                }
                Err(e) => note(&format!("error screen gpu: {e}")),
            }
        }
        fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
            self.gpu = None;
        }
        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            _id: WindowId,
            event: WindowEvent,
        ) {
            if matches!(event, WindowEvent::CloseRequested) {
                event_loop.exit();
                return;
            }
            if !matches!(event, WindowEvent::RedrawRequested) {
                return;
            }
            let Some(g) = self.gpu.as_mut() else {
                return;
            };
            let (w, h) = g.renderer.size();
            let cam = rugen_render::Camera {
                screen: [w as f32, h as f32],
                center: [w as f32 * 0.5, h as f32 * 0.5],
                zoom: 1.0,
            };
            g.renderer.begin();
            draw_fatal(&mut g.renderer, &cam, w as f32, h as f32, &self.message);
            let _ = g.renderer.end(&cam, [0.05, 0.03, 0.03, 1.0]);
        }
        fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
            if let Some(g) = &self.gpu {
                g.window.request_redraw();
            }
        }
    }

    let mut builder = EventLoop::builder();
    builder.with_android_app(app);
    let event_loop = builder.build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut fatal = Fatal {
        message: message.to_string(),
        gpu: None,
    };
    event_loop.run_app(&mut fatal)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sd_listing_skips_internal_volumes() {
        let names = vec![
            "emulated".into(),
            "self".into(),
            "1A2B-3C4D".into(),
            ".nomedia".into(),
        ];
        assert_eq!(
            sd_root_from_names(&names).as_deref(),
            Some(Path::new("/storage/1A2B-3C4D/rugen"))
        );
        assert!(sd_root_from_names(&["emulated".into(), "self".into()]).is_none());
    }

    #[test]
    fn app_dir_on_sd_maps_to_shared_rugen() {
        let app = Path::new("/storage/1A2B-3C4D/Android/data/dev.rugen.app/files");
        assert_eq!(
            shared_root_from_app_dir(app).as_deref(),
            Some(Path::new("/storage/1A2B-3C4D/rugen"))
        );
        let internal = Path::new("/storage/emulated/0/Android/data/dev.rugen.app/files");
        assert!(shared_root_from_app_dir(internal).is_none());
    }

    #[test]
    fn fatal_text_wraps_for_the_error_screen() {
        let lines = wrap_fatal("rugen could not start the graphics device on this phone");
        assert!(lines.len() >= 2);
        assert!(lines.iter().all(|l| l.chars().count() <= 36));
        assert!(lines.join("").contains("graphics"));
    }

    #[test]
    fn prepare_root_makes_games_folder() {
        let root = std::env::temp_dir().join(format!("rugen-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        prepare_root(&root).unwrap();
        assert!(root.join("games").is_dir());
        let readme = std::fs::read_to_string(root.join("README.txt")).unwrap();
        assert!(readme.contains("games/"));
        assert!(readme.contains("does not include characters"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
