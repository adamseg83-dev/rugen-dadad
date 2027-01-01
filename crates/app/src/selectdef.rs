//! MUGEN 1.1 / Ikemen GO `select.def`: the classic select grid's roster.
//!
//! `[Characters]` lists slots left to right, top to bottom. A line is a
//! character (`kfm`, `kfm/alt.def`, `suave.zip:newsuave.def`), optionally
//! followed by a stage and `key=value` parameters (`order`, `boss`,
//! `hidden`, `music`, `includestage`). `randomselect` is the random slot;
//! a blank name or a lone comma is an empty slot.
//!
//! With `[game] roster = "auto"` (the default) a name that sits in
//! `chars/` and is not listed here is added after the listed order.
//! `roster = "select"` keeps the classic rule: an unlisted name stays
//! off the grid. A listed name that is missing from `chars/` keeps its
//! slot as an empty cell so the rest of the layout does not shift.
//! `[ExtraStages]` is the VS / watch stage list.

use std::path::{Path, PathBuf};

/// One `[Characters]` line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    /// A character as written (`kfm`, `kfm720/kfm720.def`, …).
    Char(CharLine),
    Random,
    Empty,
}

/// A character line of `select.def`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharLine {
    /// Name as written, before any comma.
    pub name: String,
    /// Assigned stage (`stages/kfm.def`), if the line names one.
    pub stage: Option<String>,
    pub order: i32,
    pub boss: bool,
    pub hidden: bool,
    pub include_stage: bool,
}

impl CharLine {
    fn new(name: String) -> Self {
        Self {
            name,
            stage: None,
            order: 1,
            boss: false,
            hidden: false,
            include_stage: true,
        }
    }
}

/// Parsed `select.def`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectDef {
    pub slots: Vec<Slot>,
    pub extra_stages: Vec<String>,
}

/// What a laid-out grid cell holds after matching the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Index into the available-id list passed to [`layout`].
    Char(usize),
    Random,
    Empty,
}

/// Read a `select.def`. Unknown sections are ignored; a missing file is
/// an empty roster (the caller then falls back to scanning `chars/`).
pub fn parse(text: &str) -> SelectDef {
    let mut out = SelectDef::default();
    let mut section = "";
    for raw in text.lines() {
        let line = strip_comment(raw).trim();
        if line.starts_with('[') {
            section = section_name(line);
            continue;
        }
        if line.is_empty() {
            continue;
        }
        match section {
            "characters" => out.slots.push(parse_slot(line)),
            "extrastages" => {
                let name = line.split(',').next().unwrap_or("").trim();
                if !name.is_empty() {
                    out.extra_stages.push(name.replace('\\', "/"));
                }
            }
            _ => {}
        }
    }
    out
}

/// Load `select.def` from `path`. A missing or unreadable file is `None`.
pub fn load(path: &Path) -> Option<SelectDef> {
    let bytes = std::fs::read(path).ok()?;
    Some(parse(&String::from_utf8_lossy(&bytes)))
}

/// The `select.def` a classic screenpack uses: the motif / data folder
/// first (where MUGEN keeps it), then the game root, then `data/`.
pub fn find(root: &Path, motif: &Path) -> Option<PathBuf> {
    [
        motif.join("select.def"),
        root.join("select.def"),
        root.join("data").join("select.def"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// Names a `select.def` entry can match: the folder or archive stem and
/// the def stem (`suave.zip:newsuave.def` → `suave`, `newsuave`).
pub fn entry_names(entry: &str) -> Vec<String> {
    let entry = entry.replace('\\', "/");
    let entry = entry.strip_prefix("chars/").unwrap_or(&entry).to_string();
    let stem = |s: &str| {
        let s = s.rsplit(['/', ':']).next().unwrap_or(s);
        match s.rsplit_once('.') {
            Some((a, _)) if !a.is_empty() => a.to_string(),
            _ => s.to_string(),
        }
    };
    let mut out = Vec::new();
    if let Some(first) = entry.split(['/', ':']).next() {
        out.push(stem(first));
    }
    out.push(stem(&entry));
    out.retain(|s| !s.is_empty());
    out.dedup();
    out
}

/// True when `select.def` name `want` refers to library id `id` (folder /
/// archive / def stem).
pub fn names_match(want: &str, id: &str) -> bool {
    let want = entry_names(want);
    let id_names = entry_names(id);
    want.iter()
        .any(|w| id_names.iter().any(|i| w.eq_ignore_ascii_case(i)))
        || want.iter().any(|w| w.eq_ignore_ascii_case(id))
}

/// Lay the parsed slots onto the available library ids.
///
/// Hidden characters are dropped (their slot disappears, matching Ikemen
/// `hidden = 1`). A listed character that is not in `available` becomes
/// an empty slot. Characters in `available` that `select.def` never names
/// are left out.
pub fn layout(def: &SelectDef, available: &[String]) -> Vec<Cell> {
    layout_roster(def, available, false)
}

/// Same as [`layout`], then every fighter in `available` that `select.def`
/// never names. `select.def` still decides the order of the names it lists.
pub fn layout_auto(def: &SelectDef, available: &[String]) -> Vec<Cell> {
    layout_roster(def, available, true)
}

fn layout_roster(def: &SelectDef, available: &[String], append_rest: bool) -> Vec<Cell> {
    let mut out = Vec::new();
    let mut used = vec![false; available.len()];
    for slot in &def.slots {
        match slot {
            Slot::Random => out.push(Cell::Random),
            Slot::Empty => out.push(Cell::Empty),
            Slot::Char(c) if c.hidden => {
                if let Some(i) = available.iter().position(|id| names_match(&c.name, id)) {
                    used[i] = true;
                }
            }
            Slot::Char(c) => {
                let hit = available.iter().position(|id| names_match(&c.name, id));
                if let Some(i) = hit {
                    used[i] = true;
                }
                out.push(hit.map_or(Cell::Empty, Cell::Char));
            }
        }
    }
    if append_rest {
        for (i, taken) in used.iter().enumerate() {
            if !taken {
                out.push(Cell::Char(i));
            }
        }
    }
    out
}

/// Stage path assigned to library id `id`, if the matching line names one
/// that is not `random`.
pub fn stage_for(def: &SelectDef, id: &str) -> Option<String> {
    def.slots.iter().find_map(|s| match s {
        Slot::Char(c) if names_match(&c.name, id) => c
            .stage
            .as_ref()
            .filter(|st| !st.eq_ignore_ascii_case("random"))
            .cloned(),
        _ => None,
    })
}

fn parse_slot(line: &str) -> Slot {
    let mut parts = line.split(',').map(str::trim);
    let name = parts.next().unwrap_or("");
    if name.is_empty() {
        return Slot::Empty;
    }
    if name.eq_ignore_ascii_case("randomselect") || name.eq_ignore_ascii_case("random") {
        return Slot::Random;
    }
    let mut ch = CharLine::new(name.replace('\\', "/"));
    for p in parts {
        if p.is_empty() {
            continue;
        }
        if let Some((k, v)) = p.split_once('=') {
            apply_param(&mut ch, k.trim(), v.trim());
        } else if ch.stage.is_none() {
            ch.stage = Some(p.replace('\\', "/"));
        }
    }
    Slot::Char(ch)
}

fn apply_param(ch: &mut CharLine, key: &str, value: &str) {
    match key.to_ascii_lowercase().as_str() {
        "order" => {
            if let Ok(n) = value.parse() {
                ch.order = n;
            }
        }
        "boss" => ch.boss = value.parse::<i32>().is_ok_and(|v| v != 0) || value == "1",
        "hidden" => ch.hidden = value.parse::<i32>().is_ok_and(|v| v != 0) || value == "1",
        "includestage" => {
            ch.include_stage = value.parse::<i32>().map(|v| v != 0).unwrap_or(true);
        }
        _ => {}
    }
}

fn strip_comment(line: &str) -> &str {
    line.split(';').next().unwrap_or("")
}

fn section_name(line: &str) -> &'static str {
    let inner = line
        .trim()
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or("")
        .trim();
    if inner.eq_ignore_ascii_case("characters") {
        "characters"
    } else if inner.eq_ignore_ascii_case("extrastages") {
        "extrastages"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
[Characters]
kfm, stages/kfm.def
kfm720, stages/stage0.def, order=2, boss=1
randomselect
,
missing, stages/gone.def
hiddenone, hidden=1
kfm/alt-kfm.def

[ExtraStages]
stages/stage0.def
stages\\extra.def
";

    #[test]
    fn parses_order_empty_random_and_params() {
        let d = parse(SAMPLE);
        assert_eq!(d.slots.len(), 7);
        match &d.slots[0] {
            Slot::Char(c) => {
                assert_eq!(c.name, "kfm");
                assert_eq!(c.stage.as_deref(), Some("stages/kfm.def"));
                assert!(!c.boss);
            }
            other => panic!("{other:?}"),
        }
        match &d.slots[1] {
            Slot::Char(c) => {
                assert_eq!(c.name, "kfm720");
                assert_eq!(c.order, 2);
                assert!(c.boss);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(d.slots[2], Slot::Random);
        assert_eq!(d.slots[3], Slot::Empty);
        match &d.slots[5] {
            Slot::Char(c) => assert!(c.hidden),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            d.extra_stages,
            vec!["stages/stage0.def", "stages/extra.def"]
        );
    }

    #[test]
    fn layout_keeps_select_def_order_and_hides_unlisted() {
        let d = parse(SAMPLE);
        // chars/ also has "extra" which select.def never names
        let available = vec![
            "kfm720".into(),
            "kfm".into(),
            "extra".into(),
            "hiddenone".into(),
        ];
        let cells = layout(&d, &available);
        // hiddenone dropped; missing stays empty; extra omitted
        assert_eq!(
            cells,
            vec![
                Cell::Char(1), // kfm
                Cell::Char(0), // kfm720
                Cell::Random,
                Cell::Empty,
                Cell::Empty,   // missing
                Cell::Char(1), // kfm/alt-kfm.def matches kfm
            ]
        );
        let auto = layout_auto(&d, &available);
        assert_eq!(auto.last(), Some(&Cell::Char(2)), "extra is appended");
        assert!(!auto.contains(&Cell::Char(3)), "hidden stays hidden");
        assert_eq!(stage_for(&d, "kfm").as_deref(), Some("stages/kfm.def"));
        assert_eq!(
            stage_for(&d, "kfm720").as_deref(),
            Some("stages/stage0.def")
        );
    }

    #[test]
    fn zip_and_folder_names_match() {
        assert!(names_match("suave.zip:newsuave.def", "suave"));
        assert!(names_match("chars/kfm/kfm.def", "kfm"));
        assert!(names_match("KFM", "kfm"));
        assert!(!names_match("kfm", "kfm720"));
    }

    #[test]
    fn comments_and_blank_lines_are_ignored() {
        let d = parse("[Characters]\n; skip\n\nkfm ; trailing\n");
        assert_eq!(d.slots.len(), 1);
        match &d.slots[0] {
            Slot::Char(c) => assert_eq!(c.name, "kfm"),
            other => panic!("{other:?}"),
        }
    }
}
