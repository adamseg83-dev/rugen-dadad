//! Classic launcher screen: a scrolling list of the `games/` folders,
//! drawn with the active theme's title fonts when the motif has no
//! `ui/launcher.toml`.

use rugen_render::{Camera, Renderer};
use rugen_sim::Buttons;

use crate::game::Transition;
use crate::games::Game;
use crate::lang::{t, tf};
use crate::system::SystemData;

pub struct LauncherScreen {
    games: Vec<Game>,
    cursor: usize,
    top: usize,
}

impl LauncherScreen {
    pub fn new(games: Vec<Game>) -> Self {
        Self {
            games,
            cursor: 0,
            top: 0,
        }
    }

    pub fn tick(
        &mut self,
        pressed: [Buttons; 2],
        sys: &SystemData,
        sfx: &mut dyn FnMut(Option<(i32, i32)>),
    ) -> Option<Transition> {
        let extra = usize::from(crate::android::content_root().is_some());
        let n = self.games.len() + extra + 1; // GAME FOLDER on Android, then EXIT
        let any = |f: fn(&Buttons) -> bool| pressed.iter().any(f);
        if n == 0 {
            return Some(Transition::Quit);
        }
        if any(|b| b.u) {
            self.cursor = (self.cursor + n - 1) % n;
            sfx(sys.title.move_snd);
        }
        if any(|b| b.d) {
            self.cursor = (self.cursor + 1) % n;
            sfx(sys.title.move_snd);
        }
        let visible = sys.title.visible_items.max(1);
        if self.cursor < self.top {
            self.top = self.cursor;
        } else if self.cursor >= self.top + visible {
            self.top = self.cursor + 1 - visible;
        }
        if any(|b| b.a || b.b || b.c || b.x || b.y || b.z || b.s) {
            sfx(sys.title.done_snd);
            if self.cursor < self.games.len() {
                return Some(Transition::LaunchGame(self.games[self.cursor].id.clone()));
            }
            if extra == 1 && self.cursor == self.games.len() {
                return Some(Transition::Storage);
            }
            return Some(Transition::Quit);
        }
        None
    }

    pub fn render(&mut self, r: &mut Renderer, sys: &mut SystemData) -> (Camera, [f64; 4]) {
        let lc = sys.localcoord;
        let (w, h) = r.size();
        let aspect = w as f32 / h as f32;
        let sw = lc[1] * aspect;
        let ox = -lc[0] / 2.0;
        r.rect([ox, 0.0], [ox + sw, lc[1]], [0.08, 0.07, 0.06, 1.0]);
        sys.text(
            r,
            sys.title.active_font.or(sys.title.item_font),
            t("launcher.title"),
            [sys.title.menu_pos[0], 24.0],
        );
        let hint = if self.games.is_empty() {
            drop_hint()
        } else {
            tf("launcher.n_games", &[("n", &self.games.len())])
        };
        sys.text(r, sys.title.item_font, &hint, [sys.title.menu_pos[0], 42.0]);
        let visible = sys.title.visible_items.max(1);
        let mut labels: Vec<String> = self.games.iter().map(|g| g.name.clone()).collect();
        if crate::android::content_root().is_some() {
            labels.push(t("launcher.game_folder").to_string());
        }
        labels.push(t("title.exit").to_string());
        for (i, label) in labels.iter().enumerate().skip(self.top).take(visible) {
            let row = (i - self.top) as f32;
            let p = [
                sys.title.menu_pos[0],
                sys.title.menu_pos[1] + sys.title.spacing[1] * row,
            ];
            let font = if i == self.cursor {
                sys.title.active_font.or(sys.title.item_font)
            } else {
                sys.title.item_font
            };
            sys.text(r, font, label, p);
        }
        (
            Camera {
                screen: [sw, lc[1]],
                center: [0.0, lc[1] / 2.0],
                zoom: (sw / lc[0]).min(1.0),
            },
            [0.08, 0.07, 0.06, 1.0],
        )
    }
}

fn drop_hint() -> String {
    if let Some(root) = crate::android::content_root() {
        tf(
            "launcher.drop_games_at",
            &[("path", &root.join("games").display())],
        )
    } else {
        t("launcher.drop_games").to_string()
    }
}

/// JSON rows for `ui/launcher.toml`.
pub fn rows(games: &[Game]) -> Vec<serde_json::Value> {
    let mut out: Vec<serde_json::Value> = games
        .iter()
        .map(|g| {
            serde_json::json!({
                "id": g.id,
                "title": g.name,
                "desc": tf(
                    "launcher.game_desc",
                    &[("chars", &g.chars), ("stages", &g.stages)],
                ),
                "action": format!("launch:{}", g.id),
            })
        })
        .collect();
    if out.is_empty() {
        out.push(serde_json::json!({
            "id": "",
            "title": t("launcher.no_games"),
            "desc": drop_hint(),
            "action": "",
        }));
    }
    if crate::android::content_root().is_some() {
        out.push(serde_json::json!({
            "id": "storage",
            "title": t("launcher.game_folder"),
            "desc": drop_hint(),
            "action": "storage",
        }));
    }
    out
}
