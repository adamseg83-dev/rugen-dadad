//! Full MUGEN games under `games/`: each folder is a self-contained
//! install (`chars/`, `stages/`, `data/` with `system.def` / `select.def`
//! / `fight.def`). Paths stay `PathBuf` so the same layout works on
//! Windows, Linux, macOS and a later Android port.

use std::path::{Path, PathBuf};

use rugen_formats::def::Def;

/// One discovered game folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// Folder name (`kof-mugen`).
    pub id: String,
    /// `[Info] name` of the screenpack, else the folder name.
    pub name: String,
    pub path: PathBuf,
    pub chars: usize,
    pub stages: usize,
}

/// `games/` next to `chars/` and `stages/`.
pub fn dir(root: &Path) -> PathBuf {
    root.join("games")
}

/// Game folders under `games/`, sorted by display name. Hidden folders
/// and folders that are not a MUGEN game are skipped. A missing `games/`
/// is an empty list (the launcher stays off).
pub fn discover(root: &Path) -> Vec<Game> {
    let dir = dir(root);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let path = e.path();
        if !path.is_dir() {
            continue;
        }
        let id = e.file_name().to_string_lossy().to_string();
        if id.starts_with('.') {
            continue;
        }
        if let Some(g) = open(&path, &id) {
            out.push(g);
        }
    }
    out.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.id.to_ascii_lowercase().cmp(&b.id.to_ascii_lowercase()))
    });
    out
}

/// Games under the chosen root, plus `Download/rugen` and `Documents/rugen`
/// on Android when those folders are readable.
pub fn discover_listed(root: &Path) -> Vec<Game> {
    let mut out = discover(root);
    for extra in crate::android::extra_library_roots() {
        for game in discover(&extra) {
            if !out.iter().any(|g| g.id.eq_ignore_ascii_case(&game.id)) {
                out.push(game);
            }
        }
    }
    out.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.id.to_ascii_lowercase().cmp(&b.id.to_ascii_lowercase()))
    });
    out
}

/// Find a game by folder name (case-insensitive).
pub fn find(root: &Path, id: &str) -> Option<Game> {
    discover_listed(root)
        .into_iter()
        .find(|g| g.id.eq_ignore_ascii_case(id))
}

/// `[Options] motif` of `data/mugen.cfg`, as the folder of that
/// `system.def`. MUGEN writes it relative to the game folder; some packs
/// write it relative to `data/`.
fn configured_screenpack(game: &Path) -> Option<PathBuf> {
    let cfg = rugen_formats::vfs::resolve(game, "data/mugen.cfg")?;
    let cfg = Def::open(cfg).ok()?;
    let motif = cfg.section("options")?.str("motif")?;
    let motif = motif.trim().trim_matches('"');
    let found = [game.to_path_buf(), game.join("data")]
        .iter()
        .find_map(|dir| rugen_formats::vfs::resolve(dir, motif))?;
    let is_system_def = found
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("system.def"));
    if !is_system_def || !found.is_file() {
        return None;
    }
    found.parent().map(Path::to_path_buf)
}

/// The screenpack folder of a game: the one `mugen.cfg` selects, else `data/`
/// when it holds `system.def`, else the game root.
pub fn screenpack_dir(game: &Path) -> PathBuf {
    if let Some(dir) = configured_screenpack(game) {
        return dir;
    }
    let data = game.join("data");
    if data.join("system.def").is_file() {
        data
    } else if game.join("system.def").is_file() {
        game.to_path_buf()
    } else {
        data
    }
}

fn open(path: &Path, id: &str) -> Option<Game> {
    if !path.join("chars").is_dir() {
        return None;
    }
    let motif = screenpack_dir(path);
    if !motif.join("system.def").is_file() {
        return None;
    }
    let name = Def::open(motif.join("system.def"))
        .ok()
        .and_then(|d| {
            d.section("info")
                .and_then(|s| s.str("name").map(|n| n.trim().to_string()))
                .filter(|n| !n.is_empty())
        })
        .unwrap_or_else(|| id.to_string());
    Some(Game {
        id: id.to_string(),
        name,
        path: path.to_path_buf(),
        chars: count_entries(&path.join("chars")),
        stages: count_entries(&path.join("stages")),
    })
}

fn count_entries(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            !n.starts_with('.') && n != "originals"
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_game(root: &Path, id: &str, name: &str) {
        let g = root.join("games").join(id);
        std::fs::create_dir_all(g.join("chars")).unwrap();
        std::fs::create_dir_all(g.join("stages")).unwrap();
        std::fs::create_dir_all(g.join("data")).unwrap();
        std::fs::write(
            g.join("data").join("system.def"),
            format!("[Info]\nname = \"{name}\"\n"),
        )
        .unwrap();
        std::fs::write(g.join("chars").join("kfm"), b"").unwrap();
    }

    #[test]
    fn discovers_games_and_skips_incomplete_folders() {
        let root = std::env::temp_dir().join(format!("rugen-games-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_game(&root, "kof", "KOF Mugen");
        write_game(&root, "sf", "Street Fighter Mugen");
        // no chars/: not a game
        std::fs::create_dir_all(root.join("games").join("notes")).unwrap();
        // hidden
        write_game(&root, ".hidden", "Hidden");
        let found = discover(&root);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, "kof");
        assert_eq!(found[0].name, "KOF Mugen");
        assert_eq!(found[1].name, "Street Fighter Mugen");
        assert!(find(&root, "SF").is_some());
        assert!(discover(&root.join("missing")).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn discovers_as_many_games_as_are_installed() {
        let root = std::env::temp_dir().join(format!("rugen-many-games-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for i in 0..24 {
            write_game(&root, &format!("game{i:02}"), &format!("Game {i:02}"));
        }
        assert_eq!(discover(&root).len(), 24);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mugen_cfg_picks_the_screenpack() {
        let root = std::env::temp_dir().join(format!("rugen-motif-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_game(&root, "kof", "Stock");
        let game = root.join("games").join("kof");
        assert_eq!(screenpack_dir(&game), game.join("data"));
        let pack = game.join("data").join("hd");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join("system.def"), "[Info]\nname = \"HD\"\n").unwrap();
        for motif in ["data/hd/system.def", "hd\\system.def"] {
            let cfg = format!("[Options]\nmotif = {motif} ; chosen\n");
            std::fs::write(game.join("data").join("mugen.cfg"), cfg).unwrap();
            assert_eq!(screenpack_dir(&game), pack, "{motif}");
        }
        assert_eq!(discover(&root)[0].name, "HD");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_games_dir_is_empty() {
        let root = std::env::temp_dir().join(format!("rugen-nogames-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert!(discover(&root).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
