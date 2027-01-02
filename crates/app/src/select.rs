//! Character and stage select: system.def `[Select Info]` grid over `[SelectBG]`,
//! fed by the content library (portraits come from the cache manifests).
//!
//! When a `select.def` is present the grid follows its `[Characters]`
//! order (empty slots, `randomselect`, per-character stages). With
//! `[game] roster = "auto"` (the default) every other fighter in `chars/`
//! is added after that order. `roster = "select"` keeps the classic rule:
//! a name `select.def` never lists stays off the grid.
//! The visible window is `rows` × `columns`; a larger roster scrolls so
//! every slot stays reachable. Screenpacks whose roster fits do not scroll.

use std::path::PathBuf;

use rugen_content::{Entry, Library, Manifest};
use rugen_render::{Camera, Draw, Renderer, TextureId};
use rugen_sim::Buttons;

use crate::game::{Mode, Transition};
use crate::lang::{t, tf};
use crate::play::FightSetup;
use crate::selectdef::{self, Cell as LayoutCell};
use crate::stage::StageVisual;
use crate::system::SystemData;
use crate::versus::Portrait;

struct Cell {
    dir: PathBuf,
    manifest: Manifest,
    small: Option<(u32, u32, Vec<u8>, [i32; 2])>,
    big: Option<(u32, u32, Vec<u8>, [i32; 2])>,
    small_tex: Option<TextureId>,
    big_tex: Option<TextureId>,
    /// Stage assigned in select.def, if any.
    stage: Option<String>,
    /// Portrait scale: motif width over the character's `localcoord` width.
    zoom: f32,
}

/// The width of a character's `localcoord` from its .def text; 320 (classic
/// MUGEN) when it names none.
fn def_width(def: &str) -> f32 {
    def.lines()
        .filter_map(|l| l.split(';').next()?.split_once('='))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("localcoord"))
        .and_then(|(_, v)| v.split(',').next()?.trim().parse().ok())
        .filter(|w: &f32| *w >= 1.0)
        .unwrap_or(320.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Char(usize),
    Random,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Chars,
    Stage,
    Done,
}

pub struct SelectScreen {
    mode: Mode,
    cells: Vec<Cell>,
    slots: Vec<Slot>,
    stages: Vec<Entry>,
    lib: Library,
    cursor: [[i32; 2]; 2],
    done: [bool; 2],
    /// Index into `stages` (+1), 0 = random.
    stage_idx: usize,
    phase: Phase,
    bg: Option<StageVisual>,
    tick: i32,
    /// Which sides a human controls.
    human: [bool; 2],
    random_pick: [Option<usize>; 2],
    seed: u32,
    ai_level: i32,
    /// First visible roster row (0 when the roster fits the screenpack).
    scroll: i32,
}

/// Keep `cursor_row` inside the visible window of `visible` rows.
pub fn follow_scroll(cursor_row: i32, scroll: i32, visible: i32, total_rows: i32) -> i32 {
    let visible = visible.max(1);
    let mut s = scroll;
    if cursor_row < s {
        s = cursor_row;
    }
    if cursor_row >= s + visible {
        s = cursor_row + 1 - visible;
    }
    let max_scroll = (total_rows - visible).max(0);
    s.clamp(0, max_scroll)
}

/// How many roster rows a grid of `slots` cells occupies.
pub fn roster_rows(slots: usize, columns: usize) -> i32 {
    let columns = columns.max(1);
    slots.div_ceil(columns).max(1) as i32
}

impl SelectScreen {
    pub fn new(
        mode: Mode,
        sys: &SystemData,
        lib: &Library,
        ai_level: i32,
        strict_roster: bool,
    ) -> Self {
        let bg = match StageVisual::load_prefixed(&sys.def_path, "selectbg", Some(&sys.sff_path)) {
            Ok(b) => Some(b),
            Err(e) => {
                log::warn!("select background: {e:#}");
                None
            }
        };
        let mut cells = Vec::new();
        for e in lib.chars() {
            match crate::verify::prepare_verified(lib, &e) {
                Ok((dir, m)) => {
                    let load = |p: &Option<rugen_content::PortraitInfo>| {
                        let p = p.as_ref()?;
                        let (w, h, rgba) = rugen_content::read_png(&dir.join(&p.file)).ok()?;
                        Some((w, h, rgba, p.axis))
                    };
                    let small = load(&m.portrait_small);
                    let big = load(&m.portrait_big);
                    let def = rugen_formats::vfs::read(&m.def_path(&dir)).unwrap_or_default();
                    let zoom = sys.localcoord[0] / def_width(&String::from_utf8_lossy(&def));
                    cells.push(Cell {
                        dir,
                        manifest: m,
                        small,
                        big,
                        small_tex: None,
                        big_tex: None,
                        stage: None,
                        zoom,
                    });
                }
                Err(err) => log::warn!("{}: {err}", e.id),
            }
        }
        let motif = sys.def_path.parent().unwrap_or(sys.def_path.as_path());
        let parsed = selectdef::find(&lib.root, motif).and_then(|p| selectdef::load(&p));
        let ids: Vec<String> = cells.iter().map(|c| c.manifest.id.clone()).collect();
        let slots: Vec<Slot> = match &parsed {
            Some(def) => {
                for c in &mut cells {
                    c.stage = selectdef::stage_for(def, &c.manifest.id);
                }
                let cells = if strict_roster {
                    selectdef::layout(def, &ids)
                } else {
                    selectdef::layout_auto(def, &ids)
                };
                cells
                    .into_iter()
                    .map(|c| match c {
                        LayoutCell::Char(i) => Slot::Char(i),
                        LayoutCell::Random => Slot::Random,
                        LayoutCell::Empty => Slot::Empty,
                    })
                    .collect()
            }
            None => (0..cells.len()).map(Slot::Char).collect(),
        };
        let stages = stage_list(lib, parsed.as_ref(), !strict_roster);
        let human = match mode {
            Mode::Versus => [true, true],
            Mode::Arcade
            | Mode::Training
            | Mode::Debugger
            | Mode::Tutorial
            | Mode::Arena
            | Mode::Online
            | Mode::Survival
            | Mode::BossRush
            | Mode::TimeAttack => [true, false],
            Mode::Watch | Mode::Netplay | Mode::Options | Mode::Exit => [false, false],
        };
        let s = &sys.select;
        let cols = s.columns as i32;
        let rows_total = roster_rows(slots.len(), s.columns);
        let clamp = |c: [i32; 2]| -> [i32; 2] {
            // startcell is row, column (MUGEN `p2.cursor.startcell = 0,4`)
            let row = c[0].clamp(0, (rows_total - 1).max(0));
            let col = c[1].clamp(0, (cols - 1).max(0));
            [row, col]
        };
        let cursor = [clamp(s.cursor_start[0]), clamp(s.cursor_start[1])];
        let mut screen = Self {
            mode,
            cells,
            slots,
            stages,
            lib: lib.clone(),
            cursor,
            done: [false; 2],
            stage_idx: 0,
            phase: Phase::Chars,
            bg,
            tick: 0,
            human,
            random_pick: [None, None],
            seed: 0x2545_f491,
            ai_level,
            scroll: 0,
        };
        screen.scroll = follow_scroll(
            screen.cursor[0][0].max(screen.cursor[1][0]),
            0,
            s.rows as i32,
            rows_total,
        );
        screen
    }

    fn rand(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        if n == 0 { 0 } else { (self.seed as usize) % n }
    }

    fn slot_at(&self, sys: &SystemData, c: [i32; 2]) -> Slot {
        let cols = sys.select.columns as i32;
        if c[0] < 0 || c[1] < 0 || c[1] >= cols {
            return Slot::Empty;
        }
        let i = (c[0] * cols + c[1]) as usize;
        self.slots.get(i).copied().unwrap_or(Slot::Empty)
    }

    fn rows_total(&self, sys: &SystemData) -> i32 {
        roster_rows(self.slots.len(), sys.select.columns).max(sys.select.rows as i32)
    }

    fn move_cursor(&mut self, sys: &SystemData, side: usize, d: [i32; 2]) {
        let s = &sys.select;
        let cols = s.columns as i32;
        let rows_total = self.rows_total(sys);
        if s.rows == 0 || cols <= 0 {
            return;
        }
        let mut c = [self.cursor[side][0] + d[0], self.cursor[side][1] + d[1]];
        if s.wrapping {
            c = [(c[0] + rows_total) % rows_total, (c[1] + cols) % cols];
        } else if c[0] < 0 || c[0] >= rows_total || c[1] < 0 || c[1] >= cols {
            return;
        }
        if !s.move_over_empty {
            c = self.seek_filled(sys, c, d, self.cursor[side]);
        }
        self.cursor[side] = c;
        // the cursor that moved pulls the visible window; the other cursor
        // may sit off-screen until it moves (shared scrolling grid)
        self.scroll = follow_scroll(c[0], self.scroll, s.rows as i32, rows_total);
    }

    /// Walk in `d` until a non-empty slot, or stay at `fallback`.
    fn seek_filled(
        &self,
        sys: &SystemData,
        mut c: [i32; 2],
        d: [i32; 2],
        fallback: [i32; 2],
    ) -> [i32; 2] {
        let cols = sys.select.columns as i32;
        let rows_total = self.rows_total(sys);
        for _ in 0..(rows_total * cols).max(1) {
            if !matches!(self.slot_at(sys, c), Slot::Empty) {
                return c;
            }
            if d == [0, 0] {
                break;
            }
            c = [c[0] + d[0], c[1] + d[1]];
            if sys.select.wrapping {
                c = [(c[0] + rows_total) % rows_total, (c[1] + cols) % cols];
            } else if c[0] < 0 || c[0] >= rows_total || c[1] < 0 || c[1] >= cols {
                break;
            }
        }
        // last row may be short: land on any filled slot of the row we tried
        let row = fallback[0] + d[0];
        if d[0] != 0 && row >= 0 && row < rows_total {
            for col in 0..cols {
                let at = [row, col];
                if !matches!(self.slot_at(sys, at), Slot::Empty) {
                    return at;
                }
            }
        }
        fallback
    }

    fn setup(&mut self) -> Option<Transition> {
        let pick = |me: &Self, side: usize| -> Option<PathBuf> {
            let i = me.random_pick[side]?;
            let c = me.cells.get(i)?;
            Some(c.manifest.def_path(&c.dir))
        };
        let p1 = pick(self, 0)?;
        let p2 = pick(self, 1)?;
        let assigned = self
            .random_pick
            .iter()
            .flatten()
            .find_map(|&i| self.cells.get(i).and_then(|c| c.stage.clone()));
        let stage = if let Some(want) = assigned.as_deref() {
            self.stage_by_name(want).or_else(|| self.picked_stage())
        } else {
            self.picked_stage()
        };
        let stage = stage.and_then(|e| {
            self.lib
                .prepare_stage(&e)
                .map(|(d, m)| m.def_path(&d))
                .map_err(|err| log::warn!("stage {}: {err}", e.id))
                .ok()
        });
        let stage = stage.or_else(|| self.lib.default_stage());
        let ai = |human: bool| if human { 0 } else { self.ai_level };
        let tutorial = self.mode == Mode::Tutorial;
        let setup = FightSetup {
            sim: Default::default(),
            life: None,
            p1: p1.clone(),
            p2: if tutorial { p1 } else { p2 },
            stage,
            ai: match self.mode {
                Mode::Training | Mode::Tutorial | Mode::Debugger => [0, 0],
                _ => [ai(self.human[0]), ai(self.human[1])],
            },
            net: None,
            tutorial,
            ids: [String::new(), String::new()],
            mode: Some(self.mode),
            fighter_size: None,
            arena_ai: None,
            round_time: None,
            teams: None,
            run: None,
            seed: None,
        };
        if tutorial {
            return Some(Transition::Fight(setup));
        }
        let portrait = |me: &Self, side: usize| {
            let c = me.random_pick[side].and_then(|i| me.cells.get(i));
            Portrait::new(
                c.map(|c| c.manifest.display_name.clone())
                    .unwrap_or_default(),
                c.and_then(|c| c.big.clone()),
            )
            .zoomed(c.map_or(1.0, |c| c.zoom))
        };
        Some(Transition::Versus(
            setup,
            [portrait(self, 0), portrait(self, 1)],
        ))
    }

    fn picked_stage(&mut self) -> Option<Entry> {
        if self.stage_idx == 0 {
            let n = self.stages.len();
            if n == 0 {
                None
            } else {
                let k = self.rand(n);
                self.stages.get(k).cloned()
            }
        } else {
            self.stages.get(self.stage_idx - 1).cloned()
        }
    }

    fn stage_by_name(&self, want: &str) -> Option<Entry> {
        let want = want.replace('\\', "/");
        let stem = want
            .rsplit('/')
            .next()
            .unwrap_or(&want)
            .rsplit_once('.')
            .map(|(a, _)| a)
            .unwrap_or(&want);
        self.stages
            .iter()
            .find(|e| e.id.eq_ignore_ascii_case(stem) || e.id.eq_ignore_ascii_case(&want))
            .cloned()
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// A finger on the select screen, at `x`,`y` in the screen's world
    /// space. Returns the button presses it stands for: the first tap on a
    /// portrait moves the cursor there, a tap on the cursor picks it. On the
    /// stage strip the screen's thirds are previous, confirm and next.
    pub fn tap(&mut self, sys: &SystemData, x: f32, y: f32) -> Option<[Buttons; 2]> {
        let mut out = [Buttons::default(); 2];
        match self.phase {
            Phase::Chars => {
                let side = (0..2).find(|&s| self.human[s] && !self.done[s])?;
                let s = &sys.select;
                let ox = -sys.localcoord[0] / 2.0;
                let pitch = [
                    s.cell_size[0] + s.cell_spacing,
                    s.cell_size[1] + s.cell_spacing,
                ];
                let (dx, dy) = (x - ox - s.pos[0], y - s.pos[1]);
                if dx < 0.0 || dy < 0.0 {
                    return None;
                }
                let col = (dx / pitch[0].max(1.0)) as usize;
                let row = (dy / pitch[1].max(1.0)) as usize;
                if col >= s.columns || row >= s.rows {
                    return None;
                }
                let at = [self.scroll + row as i32, col as i32];
                if matches!(self.slot_at(sys, at), Slot::Empty) {
                    return None;
                }
                if self.cursor[side] == at {
                    out[side].a = true;
                } else {
                    self.cursor[side] = at;
                }
            }
            Phase::Stage => {
                let side = if self.human[0] { 0 } else { 1 };
                let third = sys.localcoord[0] / 6.0;
                if x < -third {
                    out[side].l = true;
                } else if x > third {
                    out[side].r = true;
                } else {
                    out[side].a = true;
                }
            }
            Phase::Done => return None,
        }
        Some(out)
    }

    pub fn tick(
        &mut self,
        pressed: [Buttons; 2],
        sys: &SystemData,
        sfx: &mut dyn FnMut(Option<(i32, i32)>),
    ) -> Option<Transition> {
        self.tick += 1;
        if let Some(b) = self.bg.as_mut() {
            b.step();
        }
        if self.cells.is_empty() {
            return Some(Transition::Title);
        }
        match self.phase {
            Phase::Chars => {
                for (side, &b) in pressed.iter().enumerate() {
                    if self.done[side] {
                        continue;
                    }
                    if !self.human[side] {
                        if side == 0 || self.done[0] {
                            let ok: Vec<usize> = self
                                .slots
                                .iter()
                                .filter_map(|s| match s {
                                    Slot::Char(i)
                                        if !self.cells[*i]
                                            .manifest
                                            .verify
                                            .as_ref()
                                            .is_some_and(|v| v.is_broken()) =>
                                    {
                                        Some(*i)
                                    }
                                    _ => None,
                                })
                                .collect();
                            let pool = if ok.is_empty() {
                                (0..self.cells.len()).collect()
                            } else {
                                ok
                            };
                            if !pool.is_empty() {
                                let k = pool[self.rand(pool.len())];
                                self.random_pick[side] = Some(k);
                                self.done[side] = true;
                            }
                        }
                        continue;
                    }
                    if b.u {
                        self.move_cursor(sys, side, [-1, 0]);
                        sfx(sys.select.move_snd[side]);
                    }
                    if b.d {
                        self.move_cursor(sys, side, [1, 0]);
                        sfx(sys.select.move_snd[side]);
                    }
                    if b.l {
                        self.move_cursor(sys, side, [0, -1]);
                        sfx(sys.select.move_snd[side]);
                    }
                    if b.r {
                        self.move_cursor(sys, side, [0, 1]);
                        sfx(sys.select.move_snd[side]);
                    }
                    let accept = b.a || b.b || b.c || b.x || b.y || b.z || b.s;
                    if accept {
                        match self.slot_at(sys, self.cursor[side]) {
                            Slot::Empty => sfx(sys.select.cancel_snd),
                            Slot::Random => {
                                if let Some(i) = self.pick_random() {
                                    self.random_pick[side] = Some(i);
                                    self.done[side] = true;
                                    sfx(sys.select.done_snd[side]);
                                } else {
                                    sfx(sys.select.cancel_snd);
                                }
                            }
                            Slot::Char(i) => {
                                let broken = self.cells[i]
                                    .manifest
                                    .verify
                                    .as_ref()
                                    .is_some_and(|v| v.is_broken());
                                if broken {
                                    sfx(sys.select.cancel_snd);
                                } else {
                                    self.random_pick[side] = Some(i);
                                    self.done[side] = true;
                                    sfx(sys.select.done_snd[side]);
                                }
                            }
                        }
                    }
                }
                if self.done[0] && self.done[1] {
                    self.phase = Phase::Stage;
                    self.preselect_stage();
                    if (!self.human[0] && !self.human[1]) || self.mode == Mode::Tutorial {
                        self.phase = Phase::Done;
                    }
                }
            }
            Phase::Stage => {
                let n = self.stages.len() + 1;
                let b = if self.human[0] {
                    pressed[0]
                } else {
                    pressed[1]
                };
                if b.l {
                    self.stage_idx = (self.stage_idx + n - 1) % n;
                    sfx(sys.select.stage_move_snd);
                }
                if b.r {
                    self.stage_idx = (self.stage_idx + 1) % n;
                    sfx(sys.select.stage_move_snd);
                }
                if b.a || b.b || b.c || b.x || b.y || b.z || b.s {
                    sfx(sys.select.stage_done_snd);
                    self.phase = Phase::Done;
                }
            }
            Phase::Done => {}
        }
        if self.phase == Phase::Done {
            return self.setup().or(Some(Transition::Title));
        }
        None
    }

    fn pick_random(&mut self) -> Option<usize> {
        let ok: Vec<usize> = self
            .slots
            .iter()
            .filter_map(|s| match s {
                Slot::Char(i)
                    if !self.cells.get(*i).is_some_and(|c| {
                        c.manifest.verify.as_ref().is_some_and(|v| v.is_broken())
                    }) =>
                {
                    Some(*i)
                }
                _ => None,
            })
            .collect();
        if ok.is_empty() {
            return None;
        }
        let k = self.rand(ok.len());
        Some(ok[k])
    }

    fn preselect_stage(&mut self) {
        let assigned = self
            .random_pick
            .iter()
            .flatten()
            .find_map(|&i| self.cells.get(i).and_then(|c| c.stage.clone()));
        if let Some(want) = assigned
            && let Some(e) = self.stage_by_name(&want)
            && let Some(i) = self.stages.iter().position(|s| s.id == e.id)
        {
            self.stage_idx = i + 1;
        }
    }

    fn upload(r: &mut Renderer, src: &Option<(u32, u32, Vec<u8>, [i32; 2])>) -> Option<TextureId> {
        let (w, h, rgba, _) = src.as_ref()?;
        Some(r.add_rgba(*w, *h, rgba))
    }

    pub fn render(&mut self, r: &mut Renderer, sys: &mut SystemData) -> (Camera, [f64; 4]) {
        let lc = sys.localcoord;
        let (w, h) = r.size();
        let aspect = w as f32 / h as f32;
        let sw = lc[1] * aspect;
        let clear = self
            .bg
            .as_ref()
            .map_or([0.0, 0.0, 0.0, 1.0], |b| b.clear_color);
        if let Some(b) = self.bg.as_mut() {
            b.draw(r, 0, [0.0, 0.0], 1.0, sw, Default::default());
        }
        let ox = -lc[0] / 2.0;
        let s = sys.select.clone();
        let title = match self.mode {
            Mode::Arcade => t("select.arcade"),
            Mode::Versus => t("select.vs_mode"),
            Mode::Training => t("select.training"),
            Mode::Watch => t("select.watch"),
            Mode::Arena => t("select.arena"),
            Mode::Tutorial => t("select.tutorial"),
            Mode::Debugger => t("select.debugger"),
            Mode::Online => t("select.online"),
            Mode::Survival => t("select.survival"),
            Mode::BossRush => t("select.boss_rush"),
            Mode::TimeAttack => t("select.time_attack"),
            Mode::Netplay | Mode::Options | Mode::Exit => "",
        };
        sys.text(r, s.title_font, title, s.title_offset);
        let rows_total = self.rows_total(sys);
        for vis_row in 0..s.rows {
            for col in 0..s.columns {
                let row = self.scroll as usize + vis_row;
                let x = s.pos[0] + col as f32 * (s.cell_size[0] + s.cell_spacing);
                let y = s.pos[1] + vis_row as f32 * (s.cell_size[1] + s.cell_spacing);
                let idx = row * s.columns + col;
                let slot = self.slots.get(idx).copied().unwrap_or(Slot::Empty);
                let show_box = match slot {
                    Slot::Empty => s.show_empty,
                    _ => true,
                };
                if show_box
                    && let Some((g, n)) = s.cell_bg
                    && let Some(p) = sys.sheet.get(r, g, n)
                {
                    let d = Draw::new(p.tex, p.pal, [x + ox, y], p.axis);
                    r.draw(d);
                }
                match slot {
                    Slot::Empty => {}
                    Slot::Random => {
                        if let Some((g, n)) = s.cell_random.or(s.cell_bg)
                            && let Some(p) = sys.sheet.get(r, g, n)
                        {
                            let d = Draw::new(
                                p.tex,
                                p.pal,
                                [x + ox + s.portrait_offset[0], y + s.portrait_offset[1]],
                                p.axis,
                            );
                            r.draw(d);
                        }
                    }
                    Slot::Char(i) => {
                        let Some(cell) = self.cells.get_mut(i) else {
                            continue;
                        };
                        if cell.small_tex.is_none() {
                            cell.small_tex = Self::upload(r, &cell.small);
                        }
                        if let Some(tex) = cell.small_tex
                            && let Some((_, _, _, axis)) = cell.small
                        {
                            let mut d = Draw::new(
                                tex,
                                None,
                                [x + ox + s.portrait_offset[0], y + s.portrait_offset[1]],
                                [axis[0] as f32, axis[1] as f32],
                            );
                            d.scale = s.portrait_scale.map(|v| v * cell.zoom);
                            r.draw(d);
                        }
                        let badge = match cell.manifest.verify.as_ref().map(|v| v.verdict.as_str())
                        {
                            Some("verified") => Some([0.2, 0.9, 0.3, 1.0]),
                            Some("warn") => Some([1.0, 0.8, 0.1, 1.0]),
                            Some("broken") => Some([1.0, 0.15, 0.15, 1.0]),
                            _ => None,
                        };
                        if let Some(c) = badge {
                            let bx = x + ox + s.cell_size[0] - 5.0;
                            let by = y + s.cell_size[1] - 5.0;
                            r.rect(
                                [bx - 1.0, by - 1.0],
                                [bx + 4.0, by + 4.0],
                                [0.0, 0.0, 0.0, 0.8],
                            );
                            r.rect([bx, by], [bx + 3.0, by + 3.0], c);
                        }
                        if cell.manifest.verify.as_ref().is_some_and(|v| v.is_broken()) {
                            r.rect(
                                [x + ox, y],
                                [x + ox + s.cell_size[0], y + s.cell_size[1]],
                                [0.0, 0.0, 0.0, 0.55],
                            );
                        }
                    }
                }
            }
        }
        let _ = rows_total;
        for side in 0..2 {
            if !self.human[side] {
                continue;
            }
            let c = self.cursor[side];
            let vis = c[0] - self.scroll;
            if vis < 0 || vis >= s.rows as i32 {
                continue;
            }
            let x = s.pos[0] + c[1] as f32 * (s.cell_size[0] + s.cell_spacing);
            let y = s.pos[1] + vis as f32 * (s.cell_size[1] + s.cell_spacing);
            let spr = if self.done[side] {
                s.cursor_done[side]
            } else {
                s.cursor_active[side]
            };
            if let Some((g, n)) = spr
                && let Some(p) = sys.sheet.get(r, g, n)
            {
                r.draw(Draw::new(p.tex, p.pal, [x + ox, y], p.axis));
            } else {
                // an animated cursor (`cursor.active.anim`): mark the cell anyway
                let colour = [[1.0, 0.85, 0.1, 1.0], [0.2, 0.6, 1.0, 1.0]][side];
                let (x0, y0) = (x + ox, y);
                let (x1, y1) = (x0 + s.cell_size[0], y0 + s.cell_size[1]);
                let edge = (s.cell_size[0] * 0.07).max(1.0);
                r.rect([x0, y0], [x1, y0 + edge], colour);
                r.rect([x0, y1 - edge], [x1, y1], colour);
                r.rect([x0, y0], [x0 + edge, y1], colour);
                r.rect([x1 - edge, y0], [x1, y1], colour);
            }
        }
        for side in 0..2 {
            let idx = match (self.random_pick[side], self.human[side]) {
                (Some(i), _) => Some(i),
                (None, true) => match self.slot_at(sys, self.cursor[side]) {
                    Slot::Char(i) => Some(i),
                    Slot::Random | Slot::Empty => None,
                },
                (None, false) => None,
            };
            let Some(i) = idx else { continue };
            let cell = &mut self.cells[i];
            if cell.big_tex.is_none() {
                cell.big_tex = Self::upload(r, &cell.big);
            }
            if let Some(tex) = cell.big_tex
                && let Some((_, _, _, axis)) = cell.big
            {
                let mut d = Draw::new(
                    tex,
                    None,
                    [s.face_offset[side][0] + ox, s.face_offset[side][1]],
                    [axis[0] as f32, axis[1] as f32],
                );
                d.scale = s.face_scale[side].map(|v| v * cell.zoom);
                d.hflip = s.face_facing[side] < 0.0;
                r.draw(d);
            }
            let name = cell.manifest.display_name.clone();
            sys.text(r, s.name_font[side], &name, s.name_offset[side]);
        }
        if self.phase != Phase::Chars || (self.done[0] && self.done[1]) {
            let name = if self.stage_idx == 0 {
                t("select.random").to_string()
            } else {
                self.stages
                    .get(self.stage_idx - 1)
                    .map(|e| e.id.clone())
                    .unwrap_or_default()
            };
            let font = if self.phase == Phase::Done {
                s.stage_done_font
            } else if (self.tick / 4) % 2 == 0 {
                s.stage_active_font
            } else {
                s.stage_active2_font.or(s.stage_active_font)
            };
            sys.text(
                r,
                font,
                &tf("select.stage_name", &[("name", &name)]),
                s.stage_pos,
            );
        }
        if let Some(b) = self.bg.as_mut() {
            b.draw(r, 1, [0.0, 0.0], 1.0, sw, Default::default());
        }
        (crate::menutouch::menu_camera(lc, w as f32, h as f32), clear)
    }
}

fn stage_list(lib: &Library, def: Option<&selectdef::SelectDef>, append_rest: bool) -> Vec<Entry> {
    let all = lib.stages();
    let Some(def) = def else {
        return all;
    };
    if def.extra_stages.is_empty() {
        return all;
    }
    let mut out = Vec::new();
    for path in &def.extra_stages {
        let stem = path
            .replace('\\', "/")
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .rsplit_once('.')
            .map(|(a, _)| a.to_string())
            .unwrap_or_else(|| path.clone());
        if let Some(e) = all.iter().find(|e| e.id.eq_ignore_ascii_case(&stem))
            && !out.iter().any(|o: &Entry| o.id == e.id)
        {
            out.push(e.clone());
        }
    }
    // character-assigned stages that ExtraStages omitted still need to load
    for slot in &def.slots {
        if let selectdef::Slot::Char(c) = slot
            && c.include_stage
            && let Some(st) = &c.stage
        {
            let stem = st
                .replace('\\', "/")
                .rsplit('/')
                .next()
                .unwrap_or(st)
                .rsplit_once('.')
                .map(|(a, _)| a.to_string())
                .unwrap_or_else(|| st.clone());
            if let Some(e) = all.iter().find(|e| e.id.eq_ignore_ascii_case(&stem))
                && !out.iter().any(|o: &Entry| o.id == e.id)
            {
                out.push(e.clone());
            }
        }
    }
    if out.is_empty() {
        return all;
    }
    if append_rest {
        for e in all {
            if !out.iter().any(|o| o.id == e.id) {
                out.push(e);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roster_that_fits_does_not_scroll() {
        assert_eq!(follow_scroll(0, 0, 2, 2), 0);
        assert_eq!(follow_scroll(1, 0, 2, 2), 0);
        assert_eq!(roster_rows(10, 5), 2);
        assert_eq!(roster_rows(7, 5), 2);
    }

    #[test]
    fn moving_past_the_visible_window_scrolls() {
        // 5 columns, 2 visible rows, 4 roster rows
        assert_eq!(follow_scroll(2, 0, 2, 4), 1);
        assert_eq!(follow_scroll(3, 1, 2, 4), 2);
        // moving back up
        assert_eq!(follow_scroll(1, 2, 2, 4), 1);
        assert_eq!(follow_scroll(0, 1, 2, 4), 0);
        // clamp at the last page
        assert_eq!(follow_scroll(3, 2, 2, 4), 2);
    }

    #[test]
    fn wrapping_to_the_first_row_scrolls_home() {
        assert_eq!(follow_scroll(0, 2, 2, 4), 0);
        assert_eq!(follow_scroll(3, 0, 2, 4), 2);
    }
}

#[cfg(test)]
mod def_width_tests {
    use super::def_width;

    #[test]
    fn localcoord_width_comes_from_the_def_and_defaults_to_320() {
        assert_eq!(def_width("[Info]\nlocalcoord = 1280,720 ;hd"), 1280.0);
        assert_eq!(def_width("[Info]\n;localcoord = 1427,240\n"), 320.0);
    }
}
