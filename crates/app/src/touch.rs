//! On-screen fight controls, with a live editor.
//!
//! Menus keep the existing touch / mouse path. During a fight the overlay
//! feeds P1. Each button has its own label, size and colour. A button can
//! hold one input, or play a combo such as `D,B,D,B,a` as one press.
//! EDIT opens the editor: drag to move, then SIZE, COLOR, TEXT and COMBO.
//! The layout is saved as `touch.json` in the library root.

use std::path::PathBuf;

use rugen_render::Renderer;
use rugen_sim::Buttons;
use serde::{Deserialize, Serialize};

/// Frames each combo step is held.
const STEP_FRAMES: u8 = 3;

/// One finger on the glass.
#[derive(Clone, Copy, Debug)]
struct Finger {
    id: u64,
    x: f32,
    y: f32,
}

/// What a layout button does while the fight is running.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Hold(Hold),
    Combo(String),
    Start,
    Edit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    U,
    D,
    L,
    R,
    A,
    B,
    C,
    X,
    Y,
    Z,
}

/// One on-screen button. Position and size are fractions of the window.
#[derive(Clone, Debug)]
pub struct TouchButton {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: [f32; 3],
    action: Action,
}

/// Which editor panel is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    None,
    Text,
    Combo,
}

/// A combo being played back, one step at a time.
#[derive(Clone, Debug)]
struct Macro {
    steps: Vec<Buttons>,
    index: usize,
    left: u8,
}

/// Virtual pad plus the in-fight editor.
pub struct TouchPad {
    pub enabled: bool,
    pub opacity: f32,
    fingers: Vec<Finger>,
    /// Window size in pixels.
    size: (f32, f32),
    buttons: Vec<TouchButton>,
    editing: bool,
    selected: Option<usize>,
    panel: Panel,
    draft: String,
    /// Finger that started a drag, and the button it grabbed.
    drag: Option<(u64, usize)>,
    macro_play: Option<Macro>,
    /// Previous frame's combo-button downs, so a press starts once.
    combo_down: Vec<bool>,
    facing: f32,
    store: Option<PathBuf>,
}

impl Default for TouchPad {
    fn default() -> Self {
        let enabled = cfg!(target_os = "android") || std::env::var_os("RUGEN_TOUCH").is_some();
        Self {
            enabled,
            opacity: 0.55,
            fingers: Vec::new(),
            size: (1280.0, 720.0),
            buttons: default_layout(),
            editing: false,
            selected: None,
            panel: Panel::None,
            draft: String::new(),
            drag: None,
            macro_play: None,
            combo_down: Vec::new(),
            facing: 1.0,
            store: None,
        }
    }
}

impl TouchPad {
    /// Load `touch.json` when it exists; otherwise keep the default layout.
    pub fn open(path: PathBuf) -> Self {
        let mut pad = Self {
            store: Some(path),
            ..Self::default()
        };
        pad.load();
        pad
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.size = (w.max(1) as f32, h.max(1) as f32);
    }

    pub fn editing(&self) -> bool {
        self.editing
    }

    pub fn set_facing(&mut self, facing: f32) {
        self.facing = if facing < 0.0 { -1.0 } else { 1.0 };
    }

    /// Advance a running combo by one fight tick.
    pub fn tick(&mut self) {
        if self.editing || !self.enabled {
            self.macro_play = None;
            return;
        }
        let fresh = self.macro_play.is_none();
        self.arm_combos();
        // the tick that starts a combo shows its first step; later ticks
        // count that step down
        if fresh && self.macro_play.is_some() {
            return;
        }
        if let Some(m) = self.macro_play.as_mut() {
            if m.left > 0 {
                m.left -= 1;
            }
            if m.left == 0 {
                m.index += 1;
                if m.index >= m.steps.len() {
                    self.macro_play = None;
                } else {
                    m.left = STEP_FRAMES;
                }
            }
        }
    }

    pub fn set(&mut self, id: u64, x: f32, y: f32, down: bool) {
        let was = self.fingers.iter().any(|f| f.id == id);
        self.fingers.retain(|f| f.id != id);
        if down {
            self.fingers.push(Finger { id, x, y });
        }
        if self.editing {
            self.edit_pointer(id, x, y, down, was);
            return;
        }
        if down && !was && self.hit_action(x, y) == Some(Action::Edit) {
            self.enter_edit();
        }
    }

    pub fn clear(&mut self) {
        self.fingers.clear();
        self.drag = None;
        self.macro_play = None;
    }

    pub fn finger_down(&self, id: u64) -> bool {
        self.fingers.iter().any(|f| f.id == id)
    }

    /// P1 buttons currently held on the overlay, plus a combo step.
    pub fn buttons(&self) -> Buttons {
        if !self.enabled || self.editing {
            return Buttons::default();
        }
        let mut b = Buttons::default();
        for f in &self.fingers {
            if let Some(i) = self.hit_button(f.x, f.y) {
                apply_hold(&self.buttons[i].action, &mut b);
            }
        }
        self.apply_dpad_diagonals(&mut b);
        if let Some(m) = &self.macro_play
            && let Some(step) = m.steps.get(m.index)
        {
            or_buttons(&mut b, *step);
        }
        b
    }

    /// START is not a fighter button; the shell reads it separately.
    pub fn start_held(&self) -> bool {
        if !self.enabled || self.editing {
            return false;
        }
        self.fingers.iter().any(|f| {
            self.hit_button(f.x, f.y)
                .is_some_and(|i| self.buttons[i].action == Action::Start)
        })
    }

    /// Draw the overlay. Hit tests stay in window pixels; drawing converts
    /// into the fight camera so the pad sits on the glass, not in the stage.
    pub fn draw(&self, r: &mut Renderer, cam: &rugen_render::Camera, ww: f32, wh: f32) {
        if !self.enabled {
            return;
        }
        let a = self.opacity.clamp(0.15, 0.9);
        for (i, btn) in self.buttons.iter().enumerate() {
            let held = self.button_lit(i);
            let mut col = btn.color;
            if held {
                col = [
                    (col[0] + 0.35).min(1.0),
                    (col[1] + 0.35).min(1.0),
                    (col[2] + 0.25).min(1.0),
                ];
            }
            let alpha = if held { a } else { a * 0.72 };
            self.paint_button(r, cam, btn, [col[0], col[1], col[2], alpha]);
            if self.editing && self.selected == Some(i) {
                self.outline(r, cam, ww, wh, btn, [1.0, 1.0, 1.0, 0.95]);
            }
        }
        if self.editing {
            self.draw_editor(r, cam);
        }
    }

    fn load(&mut self) {
        let Some(path) = self.store.as_ref() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let Ok(file) = serde_json::from_str::<LayoutFile>(&text) else {
            log::warn!("touch: could not read {}", path.display());
            return;
        };
        let mut buttons = Vec::new();
        for b in file.buttons {
            if let Some(btn) = b.into_button() {
                buttons.push(btn);
            }
        }
        if buttons.iter().any(|b| b.action == Action::Edit) && !buttons.is_empty() {
            uniquify(&mut buttons);
            self.buttons = buttons;
        }
    }

    fn save(&self) {
        let Some(path) = self.store.as_ref() else {
            return;
        };
        let file = LayoutFile {
            buttons: self.buttons.iter().map(SavedButton::from_button).collect(),
        };
        match serde_json::to_string_pretty(&file) {
            Ok(text) => {
                if let Err(e) = std::fs::write(path, text) {
                    log::warn!("touch: could not write {}: {e}", path.display());
                }
            }
            Err(e) => log::warn!("touch: {e}"),
        }
    }

    fn enter_edit(&mut self) {
        self.editing = true;
        self.selected = None;
        self.panel = Panel::None;
        self.draft.clear();
        self.macro_play = None;
        self.drag = None;
    }

    fn leave_edit(&mut self) {
        self.commit_panel();
        self.editing = false;
        self.selected = None;
        self.panel = Panel::None;
        self.drag = None;
        self.save();
    }

    fn edit_pointer(&mut self, id: u64, x: f32, y: f32, down: bool, was: bool) {
        if !down {
            if self.drag.is_some_and(|(fid, _)| fid == id) {
                self.drag = None;
            }
            return;
        }
        if let Some((fid, i)) = self.drag
            && fid == id
            && let Some(btn) = self.buttons.get_mut(i)
        {
            let (w, h) = self.size;
            btn.x = (x / w).clamp(btn.w * 0.5, 1.0 - btn.w * 0.5);
            btn.y = (y / h).clamp(btn.h * 0.5, 1.0 - btn.h * 0.5);
            return;
        }
        if was {
            return;
        }
        if let Some(tool) = self.hit_tool(x, y) {
            self.use_tool(tool);
            return;
        }
        if let Some(i) = self.hit_button(x, y) {
            self.selected = Some(i);
            self.drag = Some((id, i));
            self.panel = Panel::None;
        }
    }

    fn use_tool(&mut self, tool: Tool) {
        match tool {
            Tool::Add => self.add_button(),
            Tool::Del => self.delete_selected(),
            Tool::Smaller => self.scale_selected(0.85),
            Tool::Bigger => self.scale_selected(1.18),
            Tool::Color => self.cycle_color(),
            Tool::Text => self.open_text(),
            Tool::Combo => self.open_combo(),
            Tool::Save => self.save(),
            Tool::Done => self.leave_edit(),
            Tool::Key(ch) => self.type_char(ch),
            Tool::Back => {
                self.draft.pop();
            }
            Tool::Clear => self.draft.clear(),
            Tool::Ok => self.commit_panel(),
            Tool::Token(tok) => self.push_token(tok),
        }
    }

    fn add_button(&mut self) {
        let n = self
            .buttons
            .iter()
            .filter(|b| matches!(b.action, Action::Combo(_)))
            .count()
            + 1;
        let text = unique_label(&self.buttons, &format!("M{n}"));
        self.buttons.push(TouchButton {
            text,
            x: 0.50,
            y: 0.42,
            w: 0.12,
            h: 0.12,
            color: [0.95, 0.55, 0.15],
            action: Action::Combo(String::new()),
        });
        self.selected = Some(self.buttons.len() - 1);
        self.open_combo();
    }

    fn delete_selected(&mut self) {
        let Some(i) = self.selected else {
            return;
        };
        if self
            .buttons
            .get(i)
            .is_some_and(|b| b.action == Action::Edit)
        {
            return;
        }
        self.buttons.remove(i);
        self.selected = None;
        self.panel = Panel::None;
    }

    fn scale_selected(&mut self, factor: f32) {
        let Some(btn) = self.selected.and_then(|i| self.buttons.get_mut(i)) else {
            return;
        };
        btn.w = (btn.w * factor).clamp(0.05, 0.28);
        btn.h = (btn.h * factor).clamp(0.06, 0.28);
    }

    fn cycle_color(&mut self) {
        let Some(btn) = self.selected.and_then(|i| self.buttons.get_mut(i)) else {
            return;
        };
        let i = PALETTE
            .iter()
            .position(|c| close_color(*c, btn.color))
            .map(|i| (i + 1) % PALETTE.len())
            .unwrap_or(0);
        btn.color = PALETTE[i];
    }

    fn open_text(&mut self) {
        let Some(i) = self.selected else {
            return;
        };
        self.draft = self.buttons[i].text.clone();
        self.panel = Panel::Text;
    }

    fn open_combo(&mut self) {
        let Some(i) = self.selected else {
            return;
        };
        self.draft = match &self.buttons[i].action {
            Action::Combo(s) => s.clone(),
            Action::Hold(h) => hold_token(*h).to_string(),
            Action::Start => "S".into(),
            Action::Edit => return,
        };
        self.panel = Panel::Combo;
    }

    fn type_char(&mut self, ch: char) {
        if self.panel != Panel::Text {
            return;
        }
        if self.draft.chars().count() >= 8 {
            return;
        }
        self.draft.push(ch);
    }

    fn push_token(&mut self, tok: &str) {
        if self.panel != Panel::Combo {
            return;
        }
        if !self.draft.is_empty() {
            self.draft.push(',');
        }
        self.draft.push_str(tok);
    }

    fn commit_panel(&mut self) {
        let Some(i) = self.selected else {
            self.panel = Panel::None;
            return;
        };
        match self.panel {
            Panel::Text => {
                let label = self.draft.trim().to_uppercase();
                if !label.is_empty() {
                    let label = unique_label_except(&self.buttons, &label, i);
                    self.buttons[i].text = label;
                }
            }
            Panel::Combo => {
                let combo = normalize_combo(&self.draft);
                if combo.is_empty() {
                    // leave the previous action
                } else if let Some(hold) = single_hold(&combo) {
                    self.buttons[i].action = Action::Hold(hold);
                } else if combo == "S" {
                    self.buttons[i].action = Action::Start;
                } else {
                    self.buttons[i].action = Action::Combo(combo);
                }
            }
            Panel::None => {}
        }
        self.panel = Panel::None;
        self.draft.clear();
    }

    fn arm_combos(&mut self) {
        let mut down = vec![false; self.buttons.len()];
        for (i, btn) in self.buttons.iter().enumerate() {
            if !matches!(btn.action, Action::Combo(_)) {
                continue;
            }
            let pressed = self.fingers.iter().any(|f| self.hit_index(f.x, f.y, i));
            down[i] = pressed;
            let was = self.combo_down.get(i).copied().unwrap_or(false);
            if pressed
                && !was
                && let Action::Combo(spec) = &btn.action
            {
                let steps = parse_combo(spec, self.facing);
                if !steps.is_empty() {
                    self.macro_play = Some(Macro {
                        steps,
                        index: 0,
                        left: STEP_FRAMES,
                    });
                }
            }
        }
        self.combo_down = down;
    }

    fn button_lit(&self, i: usize) -> bool {
        if self.editing {
            return self.selected == Some(i);
        }
        self.fingers
            .iter()
            .any(|f| self.hit_button(f.x, f.y) == Some(i))
            || (matches!(self.buttons[i].action, Action::Combo(_))
                && self.macro_play.is_some()
                && self.combo_down.get(i).copied().unwrap_or(false))
    }

    fn apply_dpad_diagonals(&self, b: &mut Buttons) {
        let dirs: Vec<&TouchButton> = self
            .buttons
            .iter()
            .filter(|btn| {
                matches!(
                    btn.action,
                    Action::Hold(Hold::U | Hold::D | Hold::L | Hold::R)
                )
            })
            .collect();
        if dirs.len() < 4 {
            return;
        }
        let (w, h) = self.size;
        let cx = dirs.iter().map(|d| d.x).sum::<f32>() / dirs.len() as f32 * w;
        let cy = dirs.iter().map(|d| d.y).sum::<f32>() / dirs.len() as f32 * h;
        let reach = dirs
            .iter()
            .map(|d| ((d.x * w - cx).abs() + d.w * w).max((d.y * h - cy).abs() + d.h * h))
            .fold(0.0_f32, f32::max);
        for f in &self.fingers {
            let dx = f.x - cx;
            let dy = f.y - cy;
            if dx.abs() > reach || dy.abs() > reach {
                continue;
            }
            let gate = reach * 0.18;
            if dy < -gate {
                b.u = true;
            }
            if dy > gate {
                b.d = true;
            }
            if dx < -gate {
                b.l = true;
            }
            if dx > gate {
                b.r = true;
            }
        }
    }

    fn hit_action(&self, x: f32, y: f32) -> Option<Action> {
        self.hit_button(x, y)
            .map(|i| self.buttons[i].action.clone())
    }

    fn hit_button(&self, x: f32, y: f32) -> Option<usize> {
        // later buttons sit on top
        (0..self.buttons.len())
            .rev()
            .find(|&i| self.hit_index(x, y, i))
    }

    fn hit_index(&self, x: f32, y: f32, i: usize) -> bool {
        let btn = &self.buttons[i];
        let (w, h) = self.size;
        let cx = btn.x * w;
        let cy = btn.y * h;
        let hw = btn.w * w * 0.5;
        let hh = btn.h * h * 0.5;
        (x - cx).abs() <= hw && (y - cy).abs() <= hh
    }

    fn hit_tool(&self, x: f32, y: f32) -> Option<Tool> {
        let (w, h) = self.size;
        for (tool, rect) in self.tool_rects() {
            if rect.contains(x, y, w, h) {
                return Some(tool);
            }
        }
        None
    }

    fn tool_rects(&self) -> Vec<(Tool, NormRect)> {
        let mut out = Vec::new();
        let tools = [
            Tool::Add,
            Tool::Del,
            Tool::Smaller,
            Tool::Bigger,
            Tool::Color,
            Tool::Text,
            Tool::Combo,
            Tool::Save,
            Tool::Done,
        ];
        let n = tools.len() as f32;
        let gap = 0.006;
        let tw = (0.96 - gap * (n - 1.0)) / n;
        for (i, tool) in tools.into_iter().enumerate() {
            let x = 0.02 + i as f32 * (tw + gap);
            out.push((
                tool,
                NormRect {
                    x,
                    y: 0.015,
                    w: tw,
                    h: 0.07,
                },
            ));
        }
        match self.panel {
            Panel::Text => {
                let rows = ["1234567890", "QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"];
                for (r, row) in rows.iter().enumerate() {
                    let cols = row.len() as f32;
                    let kw = 0.07;
                    let total = cols * kw;
                    let x0 = (1.0 - total) * 0.5;
                    for (c, ch) in row.chars().enumerate() {
                        out.push((
                            Tool::Key(ch),
                            NormRect {
                                x: x0 + c as f32 * kw,
                                y: 0.78 + r as f32 * 0.05,
                                w: kw - 0.006,
                                h: 0.045,
                            },
                        ));
                    }
                }
                out.push((
                    Tool::Back,
                    NormRect {
                        x: 0.22,
                        y: 0.72,
                        w: 0.16,
                        h: 0.05,
                    },
                ));
                out.push((
                    Tool::Ok,
                    NormRect {
                        x: 0.62,
                        y: 0.72,
                        w: 0.16,
                        h: 0.05,
                    },
                ));
            }
            Panel::Combo => {
                // B / F are stored as back / forward; the pad shows BK / FW
                // so they are not confused with the b punch.
                let toks = ["U", "D", "L", "R", "B", "F", "a", "b", "c", "x", "y", "z"];
                for (i, tok) in toks.iter().enumerate() {
                    let col = i % 6;
                    let row = i / 6;
                    out.push((
                        Tool::Token(tok),
                        NormRect {
                            x: 0.14 + col as f32 * 0.12,
                            y: 0.78 + row as f32 * 0.08,
                            w: 0.10,
                            h: 0.07,
                        },
                    ));
                }
                out.push((
                    Tool::Clear,
                    NormRect {
                        x: 0.14,
                        y: 0.70,
                        w: 0.16,
                        h: 0.06,
                    },
                ));
                out.push((
                    Tool::Back,
                    NormRect {
                        x: 0.34,
                        y: 0.70,
                        w: 0.16,
                        h: 0.06,
                    },
                ));
                out.push((
                    Tool::Ok,
                    NormRect {
                        x: 0.54,
                        y: 0.70,
                        w: 0.16,
                        h: 0.06,
                    },
                ));
            }
            Panel::None => {}
        }
        out
    }

    fn draw_editor(&self, r: &mut Renderer, cam: &rugen_render::Camera) {
        for (tool, rect) in self.tool_rects() {
            let key;
            let label = match tool {
                Tool::Key(ch) => {
                    key = ch.to_string();
                    key.as_str()
                }
                other => other.label(),
            };
            let color = match tool {
                Tool::Done | Tool::Ok => [0.15, 0.55, 0.28, 0.92],
                Tool::Del | Tool::Clear => [0.55, 0.16, 0.16, 0.92],
                _ => [0.08, 0.08, 0.10, 0.88],
            };
            self.paint_norm(r, cam, rect, color, label);
        }
        if self.panel != Panel::None {
            let banner = NormRect {
                x: 0.18,
                y: 0.62,
                w: 0.64,
                h: 0.07,
            };
            let shown = if self.draft.is_empty() {
                "-"
            } else {
                self.draft.as_str()
            };
            self.paint_norm(r, cam, banner, [0.05, 0.05, 0.08, 0.92], shown);
        }
    }

    fn paint_button(
        &self,
        r: &mut Renderer,
        cam: &rugen_render::Camera,
        btn: &TouchButton,
        color: [f32; 4],
    ) {
        let rect = NormRect {
            x: btn.x - btn.w * 0.5,
            y: btn.y - btn.h * 0.5,
            w: btn.w,
            h: btn.h,
        };
        self.paint_norm(r, cam, rect, color, &btn.text);
    }

    fn outline(
        &self,
        r: &mut Renderer,
        cam: &rugen_render::Camera,
        ww: f32,
        wh: f32,
        btn: &TouchButton,
        color: [f32; 4],
    ) {
        let (w, h) = self.size;
        let x0 = (btn.x - btn.w * 0.5) * w;
        let y0 = (btn.y - btn.h * 0.5) * h;
        let x1 = (btn.x + btn.w * 0.5) * w;
        let y1 = (btn.y + btn.h * 0.5) * h;
        let (lx0, ly0) = window_to_logical(cam, ww, wh, x0, y0);
        let (lx1, ly1) = window_to_logical(cam, ww, wh, x1, y1);
        let t = ((lx1 - lx0).abs() * 0.04).clamp(1.0, 3.0);
        r.rect_outline(
            [lx0.min(lx1), ly0.min(ly1)],
            [lx0.max(lx1), ly0.max(ly1)],
            t,
            color,
        );
    }

    fn paint_norm(
        &self,
        r: &mut Renderer,
        cam: &rugen_render::Camera,
        rect: NormRect,
        color: [f32; 4],
        label: &str,
    ) {
        let (w, h) = self.size;
        let (x0, y0) = window_to_logical(cam, w, h, rect.x * w, rect.y * h);
        let (x1, y1) = window_to_logical(cam, w, h, (rect.x + rect.w) * w, (rect.y + rect.h) * h);
        let min = [x0.min(x1), y0.min(y1)];
        let max = [x0.max(x1), y0.max(y1)];
        r.rect(min, max, color);
        let ink = if color[0] + color[1] + color[2] < 1.2 {
            [0.95, 0.95, 0.97, 0.96]
        } else {
            [0.05, 0.05, 0.07, 0.95]
        };
        draw_label(r, label, min, max, ink);
    }
}

#[derive(Clone, Copy)]
struct NormRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl NormRect {
    fn contains(self, px: f32, py: f32, ww: f32, wh: f32) -> bool {
        let x0 = self.x * ww;
        let y0 = self.y * wh;
        px >= x0 && px <= x0 + self.w * ww && py >= y0 && py <= y0 + self.h * wh
    }
}

#[derive(Clone, Copy)]
enum Tool {
    Add,
    Del,
    Smaller,
    Bigger,
    Color,
    Text,
    Combo,
    Save,
    Done,
    Key(char),
    Back,
    Clear,
    Ok,
    Token(&'static str),
}

impl Tool {
    fn label(self) -> &'static str {
        match self {
            Tool::Add => "ADD",
            Tool::Del => "DEL",
            Tool::Smaller => "SIZE-",
            Tool::Bigger => "SIZE+",
            Tool::Color => "COLOR",
            Tool::Text => "TEXT",
            Tool::Combo => "COMBO",
            Tool::Save => "SAVE",
            Tool::Done => "DONE",
            Tool::Key(_) => "",
            Tool::Back => "BKSP",
            Tool::Clear => "CLEAR",
            Tool::Ok => "OK",
            Tool::Token("B") => "BK",
            Tool::Token("F") => "FW",
            Tool::Token(t) => t,
        }
    }
}

const PALETTE: [[f32; 3]; 8] = [
    [0.92, 0.92, 0.95],
    [0.95, 0.35, 0.32],
    [0.30, 0.55, 0.95],
    [0.30, 0.78, 0.42],
    [0.95, 0.78, 0.22],
    [0.85, 0.40, 0.85],
    [0.25, 0.82, 0.82],
    [0.95, 0.55, 0.18],
];

fn default_layout() -> Vec<TouchButton> {
    let face = |text: &str, x, y, color, hold| TouchButton {
        text: text.into(),
        x,
        y,
        w: 0.09,
        h: 0.13,
        color,
        action: Action::Hold(hold),
    };
    vec![
        face("U", 0.16, 0.58, [0.85, 0.88, 0.95], Hold::U),
        face("D", 0.16, 0.86, [0.85, 0.88, 0.95], Hold::D),
        face("L", 0.08, 0.72, [0.85, 0.88, 0.95], Hold::L),
        face("R", 0.24, 0.72, [0.85, 0.88, 0.95], Hold::R),
        face("X", 0.70, 0.56, [0.35, 0.55, 0.95], Hold::X),
        face("Y", 0.80, 0.56, [0.35, 0.75, 0.45], Hold::Y),
        face("Z", 0.90, 0.56, [0.90, 0.75, 0.25], Hold::Z),
        face("A", 0.70, 0.74, [0.90, 0.32, 0.30], Hold::A),
        face("B", 0.80, 0.74, [0.85, 0.40, 0.80], Hold::B),
        face("C", 0.90, 0.74, [0.30, 0.80, 0.82], Hold::C),
        TouchButton {
            text: "START".into(),
            x: 0.50,
            y: 0.93,
            w: 0.12,
            h: 0.08,
            color: [0.75, 0.75, 0.78],
            action: Action::Start,
        },
        TouchButton {
            text: "EDIT".into(),
            x: 0.50,
            y: 0.08,
            w: 0.12,
            h: 0.08,
            color: [0.95, 0.55, 0.15],
            action: Action::Edit,
        },
    ]
}

fn apply_hold(action: &Action, b: &mut Buttons) {
    let Action::Hold(h) = action else {
        return;
    };
    match h {
        Hold::U => b.u = true,
        Hold::D => b.d = true,
        Hold::L => b.l = true,
        Hold::R => b.r = true,
        Hold::A => b.a = true,
        Hold::B => b.b = true,
        Hold::C => b.c = true,
        Hold::X => b.x = true,
        Hold::Y => b.y = true,
        Hold::Z => b.z = true,
    }
}

fn or_buttons(dst: &mut Buttons, src: Buttons) {
    dst.u |= src.u;
    dst.d |= src.d;
    dst.l |= src.l;
    dst.r |= src.r;
    dst.a |= src.a;
    dst.b |= src.b;
    dst.c |= src.c;
    dst.x |= src.x;
    dst.y |= src.y;
    dst.z |= src.z;
    dst.s |= src.s;
}

fn hold_token(h: Hold) -> &'static str {
    match h {
        Hold::U => "U",
        Hold::D => "D",
        Hold::L => "L",
        Hold::R => "R",
        Hold::A => "a",
        Hold::B => "b",
        Hold::C => "c",
        Hold::X => "x",
        Hold::Y => "y",
        Hold::Z => "z",
    }
}

fn single_hold(combo: &str) -> Option<Hold> {
    if combo.contains(',') {
        return None;
    }
    match combo {
        "U" => Some(Hold::U),
        "D" => Some(Hold::D),
        "L" => Some(Hold::L),
        "R" => Some(Hold::R),
        "a" | "A" => Some(Hold::A),
        "b" => Some(Hold::B),
        "c" | "C" => Some(Hold::C),
        "x" | "X" => Some(Hold::X),
        "y" | "Y" => Some(Hold::Y),
        "z" | "Z" => Some(Hold::Z),
        _ => None,
    }
}

/// `D, B, D, B, a` → `D,B,D,B,a`.
fn normalize_combo(spec: &str) -> String {
    spec.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .map(canon_token)
        .collect::<Vec<_>>()
        .join(",")
}

fn canon_token(tok: &str) -> String {
    match tok {
        "U" | "u" | "UP" => "U".into(),
        "D" | "d" | "DOWN" => "D".into(),
        "L" | "l" | "LEFT" => "L".into(),
        "R" | "r" | "RIGHT" => "R".into(),
        "B" | "BACK" => "B".into(),
        "F" | "f" | "FWD" | "FORWARD" => "F".into(),
        "a" | "A" => "a".into(),
        "b" => "b".into(),
        "c" | "C" => "c".into(),
        "x" | "X" => "x".into(),
        "y" | "Y" => "y".into(),
        "z" | "Z" => "z".into(),
        "s" | "S" => "S".into(),
        other => other.to_string(),
    }
}

/// Parse a combo into per-step button masks. `B` / `F` follow `facing`
/// (`+1` faces right).
pub fn parse_combo(spec: &str, facing: f32) -> Vec<Buttons> {
    let face_right = facing >= 0.0;
    normalize_combo(spec)
        .split(',')
        .filter(|t| !t.is_empty())
        .filter_map(|tok| token_buttons(tok, face_right))
        .collect()
}

fn token_buttons(tok: &str, face_right: bool) -> Option<Buttons> {
    let mut b = Buttons::default();
    match tok {
        "U" => b.u = true,
        "D" => b.d = true,
        "L" => b.l = true,
        "R" => b.r = true,
        "B" => {
            if face_right {
                b.l = true;
            } else {
                b.r = true;
            }
        }
        "F" => {
            if face_right {
                b.r = true;
            } else {
                b.l = true;
            }
        }
        "a" => b.a = true,
        "b" => b.b = true,
        "c" => b.c = true,
        "x" => b.x = true,
        "y" => b.y = true,
        "z" => b.z = true,
        "S" => b.s = true,
        _ => return None,
    }
    Some(b)
}

fn unique_label(buttons: &[TouchButton], want: &str) -> String {
    unique_label_except(buttons, want, usize::MAX)
}

fn unique_label_except(buttons: &[TouchButton], want: &str, skip: usize) -> String {
    let base = if want.is_empty() { "BTN" } else { want };
    let taken = |s: &str| {
        buttons
            .iter()
            .enumerate()
            .any(|(i, b)| i != skip && b.text.eq_ignore_ascii_case(s))
    };
    if !taken(base) {
        return base.to_string();
    }
    for n in 2..100 {
        let cand = format!("{base}{n}");
        if !taken(&cand) {
            return cand;
        }
    }
    format!("{base}X")
}

fn uniquify(buttons: &mut [TouchButton]) {
    for i in 0..buttons.len() {
        let label = unique_label_except(buttons, &buttons[i].text, i);
        buttons[i].text = label;
    }
}

fn close_color(a: [f32; 3], b: [f32; 3]) -> bool {
    (a[0] - b[0]).abs() < 0.04 && (a[1] - b[1]).abs() < 0.04 && (a[2] - b[2]).abs() < 0.04
}

/// Window pixel → the fight camera's logical space (full-surface mapping).
pub(crate) fn window_to_logical(
    cam: &rugen_render::Camera,
    ww: f32,
    wh: f32,
    px: f32,
    py: f32,
) -> (f32, f32) {
    let ndc_x = px / ww.max(1.0) * 2.0 - 1.0;
    let ndc_y = 1.0 - py / wh.max(1.0) * 2.0;
    let lx = cam.center[0] + ndc_x * (cam.screen[0] * 0.5) / cam.zoom.max(0.001);
    let ly = cam.center[1] + (-ndc_y) * (cam.screen[1] * 0.5) / cam.zoom.max(0.001);
    (lx, ly)
}

/// 5×7 labels, drawn as small rects so the overlay needs no font file.
pub(crate) fn draw_label(
    r: &mut Renderer,
    text: &str,
    min: [f32; 2],
    max: [f32; 2],
    ink: [f32; 4],
) {
    let chars: Vec<char> = text.chars().take(42).collect();
    if chars.is_empty() {
        return;
    }
    let bw = (max[0] - min[0]).abs();
    let bh = (max[1] - min[1]).abs();
    let cols = chars.len() as f32 * 6.0 - 1.0;
    let px = (bw * 0.78 / cols).min(bh * 0.55 / 7.0).max(0.6);
    let tw = cols * px;
    let th = 7.0 * px;
    let mut x = min[0] + (bw - tw) * 0.5;
    let y = min[1] + (bh - th) * 0.5;
    for ch in chars {
        if let Some(rows) = glyph(ch) {
            for (ry, bits) in rows.iter().enumerate() {
                for cx in 0..5 {
                    if bits & (1 << (4 - cx)) != 0 {
                        let x0 = x + cx as f32 * px;
                        let y0 = y + ry as f32 * px;
                        r.rect([x0, y0], [x0 + px * 0.86, y0 + px * 0.86], ink);
                    }
                }
            }
        }
        x += 6.0 * px;
    }
}

fn glyph(ch: char) -> Option<[u8; 7]> {
    let c = ch.to_ascii_uppercase();
    Some(match c {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x0E, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x01, 0x01, 0x01, 0x01, 0x11, 0x11, 0x0E],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '/' => [0x01, 0x02, 0x04, 0x04, 0x08, 0x10, 0x10],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        _ => return None,
    })
}

#[derive(Serialize, Deserialize)]
struct LayoutFile {
    buttons: Vec<SavedButton>,
}

#[derive(Serialize, Deserialize)]
struct SavedButton {
    text: String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: [f32; 3],
    #[serde(default)]
    hold: Option<String>,
    #[serde(default)]
    combo: Option<String>,
}

impl SavedButton {
    fn from_button(b: &TouchButton) -> Self {
        let (hold, combo) = match &b.action {
            Action::Hold(h) => (Some(hold_token(*h).to_string()), None),
            Action::Combo(s) => (None, Some(s.clone())),
            Action::Start => (Some("start".into()), None),
            Action::Edit => (Some("edit".into()), None),
        };
        Self {
            text: b.text.clone(),
            x: b.x,
            y: b.y,
            w: b.w,
            h: b.h,
            color: b.color,
            hold,
            combo,
        }
    }

    fn into_button(self) -> Option<TouchButton> {
        let action = if let Some(combo) = self.combo.filter(|s| !s.is_empty()) {
            Action::Combo(normalize_combo(&combo))
        } else {
            match self.hold.as_deref().unwrap_or("") {
                "start" => Action::Start,
                "edit" => Action::Edit,
                other => Action::Hold(single_hold(other)?),
            }
        };
        Some(TouchButton {
            text: self.text,
            x: self.x.clamp(0.0, 1.0),
            y: self.y.clamp(0.0, 1.0),
            w: self.w.clamp(0.04, 0.4),
            h: self.h.clamp(0.04, 0.4),
            color: self.color,
            action,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad() -> TouchPad {
        TouchPad {
            enabled: true,
            ..TouchPad::default()
        }
    }

    #[test]
    fn default_labels_are_unique() {
        let p = pad();
        let mut labels: Vec<_> = p
            .buttons
            .iter()
            .map(|b| b.text.to_ascii_uppercase())
            .collect();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), p.buttons.len());
    }

    #[test]
    fn dpad_and_punch_hit() {
        let mut p = pad();
        p.resize(1000, 500);
        // D sits at (0.16, 0.86) → (160, 430)
        p.set(1, 160.0, 430.0, true);
        assert!(p.buttons().d);
        p.clear();
        // A sits at (0.70, 0.74) → (700, 370)
        p.set(2, 700.0, 370.0, true);
        assert!(p.buttons().a);
    }

    #[test]
    fn combo_dbdba_plays_back_and_forward() {
        let steps = parse_combo("D,B,D,B,a", 1.0);
        assert_eq!(steps.len(), 5);
        assert!(steps[0].d && !steps[0].l);
        assert!(steps[1].l && !steps[1].d);
        assert!(steps[2].d);
        assert!(steps[3].l);
        assert!(steps[4].a);
        // facing left: B is right
        let left = parse_combo("D,B,D,B,a", -1.0);
        assert!(left[1].r && !left[1].l);
    }

    #[test]
    fn combo_button_emits_the_sequence() {
        let mut p = pad();
        p.resize(1000, 500);
        p.buttons.push(TouchButton {
            text: "DBDBA".into(),
            x: 0.50,
            y: 0.45,
            w: 0.12,
            h: 0.12,
            color: [1.0, 0.5, 0.1],
            action: Action::Combo("D,B,D,B,a".into()),
        });
        // centre of that button
        p.set(1, 500.0, 225.0, true);
        p.tick();
        assert!(p.buttons().d, "first step is down");
        for _ in 0..STEP_FRAMES {
            p.tick();
        }
        assert!(p.buttons().l, "facing right, B is left");
        p.set(1, 500.0, 225.0, false);
        for _ in 0..STEP_FRAMES {
            p.tick();
        }
        assert!(p.buttons().d);
        for _ in 0..STEP_FRAMES {
            p.tick();
        }
        assert!(p.buttons().l);
        for _ in 0..STEP_FRAMES {
            p.tick();
        }
        assert!(p.buttons().a);
    }

    #[test]
    fn editor_records_dbdba() {
        let mut p = pad();
        p.resize(1280, 720);
        let tap = |p: &mut TouchPad, x: f32, y: f32| {
            p.set(1, x, y, true);
            p.set(1, x, y, false);
        };
        tap(&mut p, 640.0, 58.0);
        assert!(p.editing());
        tap(&mut p, 90.0, 36.0);
        assert_eq!(p.panel, Panel::Combo);
        tap(&mut p, 397.0, 587.0); // D
        tap(&mut p, 858.0, 587.0); // BK
        tap(&mut p, 397.0, 587.0);
        tap(&mut p, 858.0, 587.0);
        tap(&mut p, 243.0, 644.0); // a
        assert_eq!(p.draft, "D,B,D,B,a");
        tap(&mut p, 794.0, 526.0); // OK
        let m1 = p.buttons.iter().find(|b| b.text == "M1").unwrap();
        assert!(matches!(&m1.action, Action::Combo(s) if s == "D,B,D,B,a"));
    }

    #[test]
    fn editor_changes_size_color_and_text() {
        let mut p = pad();
        p.resize(1000, 500);
        p.enter_edit();
        p.selected = Some(8); // A
        let before = p.buttons[8].w;
        let color = p.buttons[8].color;
        p.scale_selected(1.18);
        p.cycle_color();
        p.open_text();
        p.draft = "PUNCH".into();
        p.commit_panel();
        assert!(p.buttons[8].w > before);
        assert_ne!(p.buttons[8].color, color);
        assert_eq!(p.buttons[8].text, "PUNCH");
        // a second button cannot keep the same label
        p.selected = Some(9);
        p.open_text();
        p.draft = "PUNCH".into();
        p.commit_panel();
        assert_ne!(p.buttons[9].text, p.buttons[8].text);
    }

    #[test]
    fn layout_roundtrip() {
        let dir = std::env::temp_dir().join("rugen-touch-test.json");
        let mut p = pad();
        p.store = Some(dir.clone());
        p.buttons[8].text = "LP".into();
        p.buttons.push(TouchButton {
            text: "DBDBA".into(),
            x: 0.5,
            y: 0.4,
            w: 0.1,
            h: 0.1,
            color: [0.2, 0.3, 0.4],
            action: Action::Combo("D,B,D,B,a".into()),
        });
        p.save();
        let mut q = TouchPad {
            enabled: true,
            store: Some(dir.clone()),
            ..TouchPad::default()
        };
        q.buttons = default_layout();
        q.load();
        assert!(q.buttons.iter().any(|b| b.text == "LP"));
        assert!(q.buttons.iter().any(|b| {
            b.text == "DBDBA" && matches!(&b.action, Action::Combo(s) if s == "D,B,D,B,a")
        }));
        let _ = std::fs::remove_file(dir);
    }
}
