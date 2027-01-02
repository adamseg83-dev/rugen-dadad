//! Android paths, asset extract, and the activity entry.
//!
//! Every launch asks where the games are: internal storage or SD card.
//! Both need storage access. The system settings screen is opened only by a
//! tap on ALLOW ACCESS, never from start-up, resume or the event loop.
//!
//! ```text
//! <volume>/rugen/   games/   chars/   stages/   themes/
//! ```
//!
//! Bundled `motif/` and `data/` are copied from the APK assets into
//! private storage, where the conversion cache also lives.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[cfg(target_os = "android")]
use rugen_content::Library;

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
    // Never fall back to the content root: before a storage choice that root
    // is `files/pending`, which does not contain the bundled screenpack.
    let assets = assets_root().unwrap_or_default();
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
    refresh_volumes();
    set_ask(Some(Ask::Pick {
        can_cancel: has_folder(),
    }));
}

/// A picked folder is in use (not the private one behind the first ask).
fn has_folder() -> bool {
    let private = private_dir().map(|p| p.join("rugen"));
    content_root().is_some_and(|root| Some(root) != private)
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

static SD: Mutex<Option<Option<PathBuf>>> = Mutex::new(None);

/// SD card `rugen` folder. The lookup reads the disk and calls into Java, so
/// it is cached; [`refresh_volumes`] looks again.
pub fn sd_root_now() -> Option<PathBuf> {
    let mut sd = SD.lock().unwrap_or_else(|e| e.into_inner());
    sd.get_or_insert_with(find_sd_root).clone()
}

/// Forget the cached SD card and access state (start-up, resume, new tap).
pub fn refresh_volumes() {
    *SD.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *ACCESS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn find_sd_root() -> Option<PathBuf> {
    // Android's own volume list first: apps usually cannot list /storage.
    #[cfg(target_os = "android")]
    if let Some(root) = sd_root_from_app_dirs() {
        return Some(root);
    }
    let mut names = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/storage") {
        for e in rd.flatten() {
            names.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    sd_root_from_names(&names)
}

static ACCESS: Mutex<Option<bool>> = Mutex::new(None);

/// The player has granted storage access (always true off Android).
pub fn has_storage_access() -> bool {
    let mut access = ACCESS.lock().unwrap_or_else(|e| e.into_inner());
    *access.get_or_insert_with(|| {
        #[cfg(target_os = "android")]
        {
            query_storage_access()
        }
        #[cfg(not(target_os = "android"))]
        {
            true
        }
    })
}

#[cfg(target_os = "android")]
fn sdk_version(env: &mut jni::JNIEnv) -> jni::errors::Result<i32> {
    env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
        .i()
}

#[cfg(target_os = "android")]
fn query_storage_access() -> bool {
    with_jni(|env, activity| {
        if sdk_version(env)? >= 30 {
            return env
                .call_static_method(
                    "android/os/Environment",
                    "isExternalStorageManager",
                    "()Z",
                    &[],
                )?
                .z();
        }
        let name = env.new_string("android.permission.WRITE_EXTERNAL_STORAGE")?;
        let granted = env
            .call_method(
                &activity,
                "checkSelfPermission",
                "(Ljava/lang/String;)I",
                &[jni::objects::JValue::Object(&name)],
            )?
            .i()?;
        Ok(granted == 0)
    })
    .unwrap_or(false)
}

/// Show the system screen or dialog that grants storage access. Call this
/// from a tap only.
#[cfg(target_os = "android")]
fn open_access_settings() {
    let opened = with_jni(|env, activity| {
        use jni::objects::{JObject, JValue};
        if sdk_version(env)? < 30 {
            let name = env.new_string("android.permission.WRITE_EXTERNAL_STORAGE")?;
            let class = env.find_class("java/lang/String")?;
            let list = env.new_object_array(1, class, &name)?;
            env.call_method(
                &activity,
                "requestPermissions",
                "([Ljava/lang/String;I)V",
                &[JValue::Object(&list), JValue::Int(1)],
            )?;
            return Ok(());
        }
        let action = env.new_string("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION")?;
        let package = env.new_string("package:dev.rugen.app")?;
        let uri = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&package)],
            )?
            .l()?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[JValue::Object(&action), JValue::Object(&uri)],
        )?;
        let start = |env: &mut jni::JNIEnv, intent: &JObject| {
            env.call_method(
                &activity,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[JValue::Object(intent)],
            )
            .map(|_| ())
        };
        if start(env, &intent).is_ok() {
            return Ok(());
        }
        // some phones only have the list of all apps
        env.exception_clear()?;
        let action = env.new_string("android.settings.MANAGE_ALL_FILES_ACCESS_PERMISSION")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        start(env, &intent)
    });
    if let Err(e) = opened {
        note(&format!("could not open the access screen: {e}"));
    }
}

/// Send the app to the background, as Back does on an Android home screen.
#[cfg(target_os = "android")]
pub fn move_to_back() {
    let moved = with_jni(|env, activity| {
        env.call_method(
            &activity,
            "moveTaskToBack",
            "(Z)Z",
            &[jni::objects::JValue::Bool(1)],
        )?;
        Ok(())
    });
    if let Err(e) = moved {
        note(&format!("back: {e}"));
    }
}

/// Close the activity and the process. winit allows one event loop per
/// process, so a process that stays alive cannot open the game again.
#[cfg(target_os = "android")]
fn close_app() -> ! {
    let _ = with_jni(|env, activity| {
        env.call_method(&activity, "finishAndRemoveTask", "()V", &[])?;
        Ok(())
    });
    std::process::exit(0)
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
    if let Some(v) = *CHOICE.lock().unwrap_or_else(|e| e.into_inner()) {
        return Some(v);
    }
    let path = choice_path()?;
    let text = std::fs::read_to_string(path).ok()?;
    Volume::parse(&text)
}

static CHOICE: Mutex<Option<Volume>> = Mutex::new(None);

fn save_choice(volume: Volume) {
    *CHOICE.lock().unwrap_or_else(|e| e.into_inner()) = Some(volume);
    if let Some(path) = choice_path() {
        let _ = std::fs::write(path, volume.as_str());
    }
}

/// Move the content root to `volume` when its folder can be written.
fn use_volume(volume: Volume) -> Result<PathBuf, Ask> {
    let Some(root) = root_for(volume) else {
        return Err(Ask::NoSd);
    };
    if !has_storage_access() {
        return Err(Ask::NeedAccess { volume });
    }
    if let Err(e) = prepare_root(&root) {
        log::warn!("android content {}: {e}", root.display());
        return Err(Ask::NeedAccess { volume });
    }
    set_root(root.clone());
    Ok(root)
}

/// Apply a volume the player picked. The pick is saved even when access is
/// still missing, so it survives a restart from the settings screen.
pub fn choose(volume: Volume) -> Result<PathBuf, Ask> {
    refresh_volumes();
    save_choice(volume);
    match use_volume(volume) {
        Ok(root) => {
            set_ask(None);
            log::info!("android content {}", root.display());
            Ok(root)
        }
        Err(ask) => {
            set_ask(Some(ask.clone()));
            Err(ask)
        }
    }
}

/// After the settings screen: use the waiting folder if it works now. Never
/// opens a screen, so resume and focus may call it.
pub fn retry_pending() -> Option<PathBuf> {
    refresh_volumes();
    let volume = match ask() {
        Some(Ask::NeedAccess { volume }) => volume,
        _ => return None,
    };
    let root = use_volume(volume).ok()?;
    set_ask(None);
    Some(root)
}

pub fn cancel_choice() {
    if matches!(ask(), Some(Ask::Pick { can_cancel: true })) {
        set_ask(None);
    } else if matches!(ask(), Some(Ask::NoSd | Ask::NeedAccess { .. })) {
        set_ask(Some(Ask::Pick {
            can_cancel: has_folder(),
        }));
    }
}

/// Android Back on the ask screen. False: nothing left to go back to.
pub fn back_ask() -> bool {
    match ask() {
        Some(Ask::Pick { can_cancel: false }) | None => false,
        Some(_) => {
            cancel_choice();
            true
        }
    }
}

/// Shared folders a file manager can open, besides the chosen `rugen` root.
/// Android 13 hides `Android/data`, so these are the drop folders that stay
/// visible. Reading them needs the same all-files access as `/rugen`.
pub fn extra_library_roots() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in [
        "/storage/emulated/0/Download/rugen",
        "/storage/emulated/0/Documents/rugen",
    ] {
        let path = PathBuf::from(path);
        if path.is_dir() {
            out.push(path);
        }
    }
    out
}

/// Extracted assets: `<private>/assets`, beside the content root.
#[cfg(any(test, target_os = "android"))]
pub fn assets_dir(private: &Path) -> PathBuf {
    private.join("assets")
}

/// Content root used until a shared games folder is writable.
#[cfg(test)]
pub fn pending_content_root(private: &Path) -> PathBuf {
    private.join("pending")
}

/// True when the extracted tree has a bundled theme the launcher can load.
#[cfg(any(test, target_os = "android"))]
pub fn screenpack_extracted(dest: &Path) -> bool {
    dest.join("motif/themes/ink/system.def").is_file()
        || dest.join("motif/themes/dojo/system.def").is_file()
}

/// Copy every indexed asset from `src` into `dest`, keeping the relative path.
/// The Android extractor uses the same index and the same destination layout.
#[cfg(test)]
pub fn install_indexed_assets(src: &Path, index: &str, dest: &Path) -> std::io::Result<usize> {
    let mut wrote = 0usize;
    for rel in parse_asset_index(index) {
        let from = src.join(&rel);
        let to = dest.join(&rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&from, &to)?;
        wrote += 1;
    }
    Ok(wrote)
}

/// Stable stamp of the asset index. A changed index extracts again.
#[cfg(any(test, target_os = "android"))]
pub fn index_stamp(index: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in index.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:x}")
}

/// Asset paths from `rugen-assets.txt`. Rejects absolute paths and `..`.
#[cfg(any(test, target_os = "android"))]
pub fn parse_asset_index(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rel) = safe_asset_rel(line) {
            out.push(rel);
        }
    }
    out
}

#[cfg(any(test, target_os = "android"))]
fn safe_asset_rel(path: &str) -> Option<String> {
    let path = path.trim().trim_start_matches("./");
    if path.is_empty() || path.starts_with('/') || path.contains('\\') {
        return None;
    }
    if path
        .split('/')
        .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return None;
    }
    Some(path.to_string())
}

/// App folder that is always writable and needs no storage permission.
#[cfg(any(test, target_os = "android"))]
pub fn private_content_root(private: &Path) -> PathBuf {
    private.join("rugen")
}

/// Start-up: open the folder used last time when it still works, then ask.
/// The private folder only backs the ask screen until a volume is chosen.
#[cfg(target_os = "android")]
pub fn boot_storage(private: PathBuf, assets: PathBuf) {
    *PRIVATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(private.clone());
    rugen_content::set_cache_base(private.join("cache"));
    let root = private_content_root(&private);
    if let Err(e) = prepare_root(&root) {
        note(&format!("private content {}: {e}", root.display()));
    }
    set_paths(root, assets);
    let last_works = load_choice().is_some_and(|v| use_volume(v).is_ok());
    set_ask(Some(Ask::Pick {
        can_cancel: last_works,
    }));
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
    paint(r, cam, ww, wh, full, [0.06, 0.05, 0.05, 1.0], "");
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
            let last = load_choice();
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
                if last == Some(Volume::Internal) {
                    "INTERNAL STORAGE  LAST USED"
                } else {
                    "INTERNAL STORAGE"
                },
            );
            let sd = match (sd_root_now().is_some(), last == Some(Volume::Sd)) {
                (false, _) => "SD CARD  NOT FOUND",
                (true, true) => "SD CARD  LAST USED",
                (true, false) => "SD CARD",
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
                    "CONTINUE",
                );
            }
        }
        Ask::NeedAccess { .. } => {
            let granted = has_storage_access();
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
                if granted {
                    "FOLDER IS READ ONLY OR DAMAGED"
                } else {
                    "STORAGE ACCESS IS NEEDED"
                },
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
                if granted { "TRY AGAIN" } else { "ALLOW ACCESS" },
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
            if hit(0.10, 0.66, 0.80, 0.12) {
                let root = choose(volume).ok();
                #[cfg(target_os = "android")]
                if root.is_none() && !has_storage_access() {
                    open_access_settings();
                }
                return root;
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
    let manager = app.asset_manager();
    let index = read_asset(&manager, "rugen-assets.txt").unwrap_or_default();
    let stamp = index_stamp(&index);
    let marker = dest.join(".extracted");
    let marked = std::fs::read_to_string(&marker).unwrap_or_default();
    if screenpack_extracted(dest) && (index.is_empty() || marked.trim() == stamp) {
        note(&format!(
            "assets already extracted, screenpack {}",
            dest.join("motif/themes/ink/system.def").display()
        ));
        return;
    }
    let _ = std::fs::create_dir_all(dest);
    let mut wrote = 0usize;
    if !index.is_empty() {
        for rel in parse_asset_index(&index) {
            match write_asset(&manager, &rel, dest) {
                Ok(()) => wrote += 1,
                Err(e) => note(&format!("asset {rel}: {e}")),
            }
        }
        note(&format!("asset index wrote {wrote} files"));
    }
    if !screenpack_extracted(dest) {
        match extract_listed(&manager, "", dest) {
            Ok(n) => note(&format!("asset list wrote {n} files")),
            Err(e) => note(&format!("asset list failed: {e}")),
        }
    }
    let ink = dest.join("motif/themes/ink/system.def");
    let data = dest.join("data/common1.cns");
    note(&format!(
        "screenpack {} data {}",
        if ink.is_file() { "ready" } else { "missing" },
        if data.is_file() { "ready" } else { "missing" }
    ));
    if screenpack_extracted(dest) {
        let _ = std::fs::write(&marker, stamp);
    } else {
        let _ = std::fs::remove_file(&marker);
        note("bundled screenpack was not extracted");
    }
}

#[cfg(target_os = "android")]
fn asset_name(path: &str) -> std::ffi::CString {
    std::ffi::CString::new(path).unwrap_or_else(|_| std::ffi::CString::new("").unwrap())
}

#[cfg(target_os = "android")]
fn read_asset(manager: &ndk::asset::AssetManager, rel: &str) -> Option<String> {
    use std::io::Read;
    let mut asset = manager.open(&asset_name(rel))?;
    let mut text = String::new();
    asset.read_to_string(&mut text).ok()?;
    Some(text)
}

#[cfg(target_os = "android")]
fn write_asset(manager: &ndk::asset::AssetManager, rel: &str, dest: &Path) -> std::io::Result<()> {
    use std::io::Read;
    let Some(mut asset) = manager.open(&asset_name(rel)) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "asset missing",
        ));
    };
    let mut buf = Vec::new();
    asset.read_to_end(&mut buf)?;
    let path = dest.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, buf)
}

/// Walk assets with the Java AssetManager, which lists subfolders.
/// The NDK directory iterator returns files only, so a walk that starts
/// at the assets root never sees `motif/` or `data/`.
#[cfg(target_os = "android")]
fn extract_listed(
    manager: &ndk::asset::AssetManager,
    prefix: &str,
    dest: &Path,
) -> Result<usize, String> {
    let mut wrote = 0usize;
    let names = list_assets(prefix)?;
    for name in names {
        if name.starts_with('.') || name == "rugen-assets.txt" {
            continue;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let Some(rel) = safe_asset_rel(&rel) else {
            continue;
        };
        let children = list_assets(&rel).unwrap_or_default();
        if !children.is_empty() {
            wrote += extract_listed(manager, &rel, dest)?;
        } else if manager.open(&asset_name(&rel)).is_some() {
            write_asset(manager, &rel, dest).map_err(|e| e.to_string())?;
            wrote += 1;
        }
    }
    Ok(wrote)
}

#[cfg(target_os = "android")]
fn list_assets(path: &str) -> Result<Vec<String>, String> {
    with_jni(|env, activity| {
        let assets = env
            .call_method(
                &activity,
                "getAssets",
                "()Landroid/content/res/AssetManager;",
                &[],
            )?
            .l()?;
        let jpath = env.new_string(path)?;
        let array = env
            .call_method(
                &assets,
                "list",
                "(Ljava/lang/String;)[Ljava/lang/String;",
                &[jni::objects::JValue::Object(&jpath)],
            )?
            .l()?;
        if array.is_null() {
            return Ok(Vec::new());
        }
        let array = jni::objects::JObjectArray::from(array);
        let n = env.get_array_length(&array)?;
        let mut out = Vec::new();
        for i in 0..n {
            let item = env.get_object_array_element(&array, i)?;
            if item.is_null() {
                continue;
            }
            let text: String = env.get_string((&item).into())?.into();
            out.push(text);
        }
        Ok(out)
    })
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

static FATAL_STATUS: Mutex<String> = Mutex::new(String::new());

/// Full-screen startup error. The activity stays open so the text can be read.
/// The last startup-log lines are drawn here: Android 13 hides `Android/data`
/// from the stock file manager.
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
    paint(r, cam, ww, wh, full, [0.08, 0.04, 0.04, 1.0], "");
    let mut y = 0.04;
    paint(
        r,
        cam,
        ww,
        wh,
        AskRect {
            x: 0.06,
            y,
            w: 0.88,
            h: 0.08,
        },
        [0.45, 0.12, 0.10, 1.0],
        "RUGEN COULD NOT START",
    );
    y += 0.10;
    for line in wrap_fatal(msg).into_iter().take(3) {
        paint(
            r,
            cam,
            ww,
            wh,
            AskRect {
                x: 0.06,
                y,
                w: 0.88,
                h: 0.055,
            },
            [0.16, 0.10, 0.10, 1.0],
            &line,
        );
        y += 0.058;
    }
    for line in log_tail(5) {
        if y > 0.70 {
            break;
        }
        paint(
            r,
            cam,
            ww,
            wh,
            AskRect {
                x: 0.06,
                y,
                w: 0.88,
                h: 0.048,
            },
            [0.10, 0.10, 0.12, 1.0],
            &line,
        );
        y += 0.05;
    }
    paint(
        r,
        cam,
        ww,
        wh,
        AskRect {
            x: 0.18,
            y: 0.78,
            w: 0.64,
            h: 0.09,
        },
        [0.18, 0.42, 0.28, 1.0],
        "COPY LOG TO DOWNLOAD",
    );
    let status = FATAL_STATUS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let status = if status.is_empty() {
        "LOG ALSO IN APP FILES".to_string()
    } else {
        status
    };
    paint(
        r,
        cam,
        ww,
        wh,
        AskRect {
            x: 0.06,
            y: 0.89,
            w: 0.88,
            h: 0.07,
        },
        [0.12, 0.12, 0.14, 1.0],
        &status,
    );
}

/// Tap on the error screen. COPY LOG writes `Download/rugen-startup.log`.
pub fn tap_fatal(x: f32, y: f32, ww: f32, wh: f32) -> bool {
    let nx = x / ww.max(1.0);
    let ny = y / wh.max(1.0);
    if (0.18..=0.82).contains(&nx) && (0.78..=0.87).contains(&ny) {
        let status = copy_log_to_download();
        *FATAL_STATUS.lock().unwrap_or_else(|e| e.into_inner()) = status;
        return true;
    }
    false
}

fn log_tail(n: usize) -> Vec<String> {
    let Some(text) = read_startup_log() else {
        return Vec::new();
    };
    tail_lines(&text, n)
}

/// Last `n` startup-log lines, shortened for the error screen.
pub fn tail_lines(text: &str, n: usize) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .take(n)
        .map(|line| {
            let line = line.trim();
            if line.chars().count() > 42 {
                line.chars().take(42).collect()
            } else {
                line.to_string()
            }
        })
        .collect();
    lines.reverse();
    lines
}

fn read_startup_log() -> Option<String> {
    for path in log_candidates() {
        if let Ok(text) = std::fs::read_to_string(&path)
            && !text.is_empty()
        {
            return Some(text);
        }
    }
    None
}

fn log_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    #[cfg(target_os = "android")]
    {
        paths.extend(LOG_PATHS.lock().unwrap_or_else(|e| e.into_inner()).clone());
    }
    if let Some(private) = private_dir() {
        paths.push(private.join("rugen").join("startup.log"));
    }
    paths.push(PathBuf::from(
        "/data/user/0/dev.rugen.app/files/rugen/startup.log",
    ));
    paths
}

fn copy_log_to_download() -> String {
    let Some(text) = read_startup_log() else {
        return "NO STARTUP LOG YET".into();
    };
    let download = PathBuf::from("/storage/emulated/0/Download/rugen-startup.log");
    if let Some(parent) = download.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(&download, &text).is_ok() {
        note("startup log copied to Download/rugen-startup.log");
        return "COPIED DOWNLOAD/RUGEN-STARTUP.LOG".into();
    }
    #[cfg(target_os = "android")]
    {
        match media_store_download("rugen-startup.log", text.as_bytes()) {
            Ok(()) => {
                note("startup log copied through MediaStore to Download");
                return "COPIED DOWNLOAD/RUGEN-STARTUP.LOG".into();
            }
            Err(e) => note(&format!("could not copy startup log: {e}")),
        }
    }
    "COPY FAILED  SEE LOGCAT".into()
}

#[cfg(target_os = "android")]
fn media_store_download(name: &str, bytes: &[u8]) -> Result<(), String> {
    with_jni(|env, activity| {
        let resolver = env
            .call_method(
                &activity,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let values = env.new_object("android/content/ContentValues", "()V", &[])?;
        let put = |env: &mut jni::JNIEnv, key: &str, value: &str| -> jni::errors::Result<()> {
            let key = env.new_string(key)?;
            let value = env.new_string(value)?;
            env.call_method(
                &values,
                "put",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    jni::objects::JValue::Object(&key),
                    jni::objects::JValue::Object(&value),
                ],
            )?;
            Ok(())
        };
        put(env, "_display_name", name)?;
        put(env, "mime_type", "text/plain")?;
        put(env, "relative_path", "Download/")?;
        let uri_text = env.new_string("content://media/external/downloads")?;
        let collection = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[jni::objects::JValue::Object(&uri_text)],
            )?
            .l()?;
        let item = env
            .call_method(
                &resolver,
                "insert",
                "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;",
                &[
                    jni::objects::JValue::Object(&collection),
                    jni::objects::JValue::Object(&values),
                ],
            )?
            .l()?;
        if item.is_null() {
            return Err(jni::errors::Error::JavaException);
        }
        let stream = env
            .call_method(
                &resolver,
                "openOutputStream",
                "(Landroid/net/Uri;)Ljava/io/OutputStream;",
                &[jni::objects::JValue::Object(&item)],
            )?
            .l()?;
        let array = env.byte_array_from_slice(bytes)?;
        env.call_method(
            &stream,
            "write",
            "([B)V",
            &[jni::objects::JValue::Object(&array)],
        )?;
        env.call_method(&stream, "close", "()V", &[])?;
        Ok(())
    })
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
    // the copy the player can open: written only once access is granted
    let shared = Path::new(INTERNAL_ROOT);
    if shared.is_dir() {
        append_log_path(&shared.join("crash.log"), line);
    }
}

/// Why Android ended the previous run (Android 11+). A native crash or a
/// kill for memory never reaches the panic hook; the system still records it.
#[cfg(target_os = "android")]
fn note_last_exit() {
    let found = with_jni(|env, activity| {
        use jni::objects::{JObject, JString, JValue};
        if sdk_version(env)? < 30 {
            return Ok(None);
        }
        let service = env.new_string("activity")?;
        let manager = env
            .call_method(
                &activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&service)],
            )?
            .l()?;
        let list = env
            .call_method(
                &manager,
                "getHistoricalProcessExitReasons",
                "(Ljava/lang/String;II)Ljava/util/List;",
                &[
                    JValue::Object(&JObject::null()),
                    JValue::Int(0),
                    JValue::Int(1),
                ],
            )?
            .l()?;
        if env.call_method(&list, "size", "()I", &[])?.i()? == 0 {
            return Ok(None);
        }
        let info = env
            .call_method(&list, "get", "(I)Ljava/lang/Object;", &[JValue::Int(0)])?
            .l()?;
        let reason = env.call_method(&info, "getReason", "()I", &[])?.i()?;
        let status = env.call_method(&info, "getStatus", "()I", &[])?.i()?;
        let text = env
            .call_method(&info, "getDescription", "()Ljava/lang/String;", &[])?
            .l()?;
        let text = if text.is_null() {
            String::new()
        } else {
            env.get_string(&JString::from(text))?.into()
        };
        Ok(Some((reason, status, text)))
    });
    if let Ok(Some((reason, status, text))) = found {
        let name = match reason {
            1 => "exit",
            2 => "signal",
            3 => "low memory",
            4 => "java crash",
            5 => "native crash",
            6 => "not responding",
            10 => "closed by user",
            _ => "other",
        };
        note(&format!(
            "previous run ended: {name} ({reason}) status {status} {text}"
        ));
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
        Ok(Ok(())) => close_app(),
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
    let assets = assets_dir(&private);
    extract_assets(&app, &assets);
    boot_storage(private, assets.clone());
    note_last_exit();
    note(&format!(
        "content {} assets {}",
        content_root().unwrap_or_default().display(),
        assets_root().unwrap_or_default().display()
    ));

    let lib = library();
    let motif = lib.motif_dir_for("ink");
    note(&format!(
        "motif {} exists {} data {}",
        motif.display(),
        motif.join("system.def").is_file(),
        lib.data_dir().display()
    ));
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
    fn asset_index_keeps_nested_files_and_rejects_escape() {
        let files = parse_asset_index(
            "motif/themes/ink/system.def\n../secret\n/etc/passwd\ndata/common1.cns\n",
        );
        assert_eq!(files, ["motif/themes/ink/system.def", "data/common1.cns"]);
        let dir = std::env::temp_dir().join(format!("rugen-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("motif/themes/ink")).unwrap();
        assert!(!screenpack_extracted(&dir));
        std::fs::write(dir.join("motif/themes/ink/system.def"), "[Files]\n").unwrap();
        assert!(screenpack_extracted(&dir));
        let _ = std::fs::remove_dir_all(&dir);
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

    /// The phone's first launch: private files, extracted assets, content
    /// root `files/pending`, no SD card and no storage choice yet.
    #[test]
    fn pending_root_still_loads_the_bundled_screenpack() {
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let data = repo.join("reference/mugen-1.1b1/data/common1.cns");
        if !data.is_file() {
            return;
        }
        let private = std::env::temp_dir().join(format!("rugen-phone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&private);
        let src = private.join("apk-assets");
        copy_tree(&repo.join("motif"), &src.join("motif"));
        std::fs::create_dir_all(src.join("data")).unwrap();
        for name in [
            "common1.cns",
            "common.snd",
            "fightfx.air",
            "fightfx.sff",
            "fight.snd",
        ] {
            std::fs::copy(
                repo.join("reference/mugen-1.1b1/data").join(name),
                src.join("data").join(name),
            )
            .unwrap();
        }
        let mut index = String::new();
        walk_files(&src, &src, &mut index);
        assert!(index.contains("motif/themes/ink/system.def"));
        assert!(index.contains("motif/themes/ink/fight.def"));
        assert!(index.contains("motif/themes/ink/ui/launcher.toml"));
        assert!(index.contains("motif/themes/ink/font/rugen-menu.def"));
        assert!(index.contains("motif/lang/en.toml"));
        assert!(index.contains("data/common1.cns"));
        assert_eq!(index_stamp(&index), index_stamp(&index));
        assert_ne!(index_stamp(&index), index_stamp(""));
        // The NDK listing never sees these: they live under folders, not at
        // the assets root. An empty root listing copies nothing.
        assert!(index.lines().all(|l| l.contains('/')));

        let assets = assets_dir(&private);
        let wrote = install_indexed_assets(&src, &index, &assets).unwrap();
        assert!(wrote > 20);
        assert!(screenpack_extracted(&assets));
        let pending = pending_content_root(&private);
        std::fs::create_dir_all(pending.join("games")).unwrap();
        assert_ne!(pending, assets);
        assert!(pending.ends_with("pending"));
        assert!(assets.ends_with("assets"));

        let lib = rugen_content::Library::open_at(pending.clone(), assets.clone());
        let motif = lib.motif_dir_for("ink");
        let data_dir = lib.data_dir();
        assert!(
            motif.starts_with(&assets),
            "motif resolved under content root: {}",
            motif.display()
        );
        assert!(data_dir.starts_with(&assets), "data {}", data_dir.display());
        assert!(motif.join("system.def").is_file());
        assert!(motif.join("fight.def").is_file());
        assert!(data_dir.join("common1.cns").is_file());
        assert!(lib.assets.join("motif/lang/en.toml").is_file());
        assert!(
            lib.stages()
                .iter()
                .any(|s| s.id.eq_ignore_ascii_case("training")),
            "built-in stages come from the extracted motif"
        );
        let sys = crate::system::SystemData::load(&motif, &data_dir).unwrap_or_else(|e| {
            panic!(
                "screenpack: {e:#}\nmotif {}\ndata {}",
                motif.display(),
                data_dir.display()
            )
        });
        assert!(sys.fonts.contains_key(&2), "menu font");
        assert!(sys.fonts.contains_key(&1), "small font");
        assert!(
            crate::uiscreen::UiScreen::available(&motif, crate::uiscreen::UiKind::Launcher),
            "launcher screen"
        );
        let config = crate::config::Config::default();
        crate::uiscreen::UiScreen::load(
            crate::uiscreen::UiKind::Launcher,
            &motif,
            &pending,
            &sys,
            &config,
            &lib,
        )
        .unwrap_or_else(|e| panic!("launcher: {e:#}"));

        // Same class of bug: assets missing, lookup falls back to pending.
        let empty = private.join("empty-assets");
        std::fs::create_dir_all(&empty).unwrap();
        let bare = rugen_content::Library::open_at(pending.clone(), empty.clone());
        let missing = bare.motif_dir_for("ink");
        assert!(
            !missing.join("system.def").is_file(),
            "empty assets must not pretend the screenpack is in pending"
        );
        let _ = std::fs::remove_dir_all(&private);
    }

    #[test]
    fn back_leaves_the_access_screen() {
        assert!(!back_ask() || ask().is_some());
        set_ask(Some(Ask::NeedAccess {
            volume: Volume::Internal,
        }));
        assert!(back_ask());
        assert!(matches!(ask(), Some(Ask::Pick { .. })));
        set_ask(None);
    }

    #[test]
    fn settings_screen_is_never_opened_from_the_loop() {
        let game = include_str!("game.rs");
        let open = ["open_access", "_settings"].concat();
        assert!(!game.contains(&open));
    }

    #[test]
    fn private_root_needs_no_shared_folder() {
        let private = Path::new("/data/user/0/dev.rugen.app/files");
        assert_eq!(
            private_content_root(private),
            PathBuf::from("/data/user/0/dev.rugen.app/files/rugen")
        );
    }

    #[test]
    fn first_launch_without_sd_asks_and_keeps_pending() {
        let private = std::env::temp_dir().join(format!("rugen-ask-{}", std::process::id()));
        let pending = pending_content_root(&private);
        assert!(pending.ends_with("files/pending") || pending.ends_with("pending"));
        assert_ne!(pending, assets_dir(&private));
        assert!(sd_root_from_names(&["emulated".into(), "self".into()]).is_none());
        set_ask(Some(Ask::NoSd));
        assert!(tap_ask(500.0, 385.0, 1000.0, 500.0).is_none());
        assert!(
            matches!(ask(), Some(Ask::Pick { can_cancel: false })),
            "ask after back: {:?}",
            ask()
        );
        set_ask(None);
    }

    #[test]
    fn error_screen_shows_the_log_tail() {
        let text = "\
1798804184 librugen.so loaded\n\
1798804184 assets extracted\n\
1798804184 content /data/user/0/dev.rugen.app/files/pending\n\
1798804184 system.def not loaded from motif /data/user/0/dev.rugen.app/files/pending/data\n";
        let tail = tail_lines(text, 3);
        assert_eq!(tail.len(), 3);
        assert!(tail.iter().any(|l| l.contains("content /data/user/0")));
        assert!(tail.last().unwrap().contains("system.def not loaded"));
        assert!(tail.iter().all(|l| l.chars().count() <= 42));
    }

    fn copy_tree(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let dest = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy_tree(&entry.path(), &dest);
            } else {
                std::fs::copy(entry.path(), dest).unwrap();
            }
        }
    }

    fn walk_files(root: &Path, dir: &Path, out: &mut String) {
        let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
        names.sort_by_key(|e| e.file_name());
        for entry in names {
            let path = entry.path();
            if path.is_dir() {
                walk_files(root, &path, out);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push_str(&rel);
                out.push('\n');
            }
        }
    }
}
