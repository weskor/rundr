//! The command palette: every command by name with its key, plus the spaces, tabs and
//! agents to jump to. Type to filter, arrows to choose, Return to run, Escape to close.

use super::keycaps;
use crate::state::Rundr;
use rune::{Cx, El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, row, text};
use rune_kit::{Keybind, Kit, TextInput};
use rune_theme_opencode::icons as ic;

/// What choosing an entry does.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// An action string (`pane.split:right`).
    Action(String),
    Space(String),
    Tab(String),
    Agent(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    /// The group it belongs to ("Command", "Space", "Tab", "Agent").
    pub kind: &'static str,
    /// What a command does, from the command table; empty for the rest.
    pub about: &'static str,
    pub pick: Pick,
}

pub struct PaletteState {
    pub edit: TextEdit,
    pub active: usize,
}

impl Default for PaletteState {
    fn default() -> Self {
        let mut edit = TextEdit::new("");
        edit.focused = true;
        PaletteState { edit, active: 0 }
    }
}

/// How well `query` matches `title`: lower is better, `None` for no match. A prefix beats a
/// word's start beats letters in order.
pub fn score(title: &str, query: &str) -> Option<u32> {
    let (t, q) = (title.to_lowercase(), query.trim().to_lowercase());
    if q.is_empty() {
        return Some(0);
    }
    if t.starts_with(&q) {
        return Some(1);
    }
    if t.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) {
        return Some(2);
    }
    if t.contains(&q) {
        return Some(3);
    }
    let mut letters = t.chars();
    q.chars().filter(|c| !c.is_whitespace()).all(|c| letters.any(|l| l == c)).then_some(4)
}

/// The entries matching `query`, best first (the table's order among equals).
pub fn filter(entries: &[Entry], query: &str) -> Vec<usize> {
    let mut hits: Vec<(u32, usize)> = entries.iter().enumerate().filter_map(|(i, e)| Some((score(&e.title, query)?, i))).collect();
    hits.sort();
    hits.into_iter().map(|(_, i)| i).collect()
}

/// Everything the palette can run now.
pub fn entries(s: &Rundr) -> Vec<Entry> {
    let mut out: Vec<Entry> = crate::commands::palette_entries()
        .into_iter()
        .map(|(title, action)| {
            let about = crate::commands::parse_action(&action).map_or("", |(c, _)| c.about);
            Entry { title, kind: "Command", about, pick: Pick::Action(action) }
        })
        .collect();
    let home = s.home();
    for sp in &s.model.spaces {
        out.push(Entry { title: format!("Go to space {}", s.model.space_name(sp, &home)), kind: "Space", about: "", pick: Pick::Space(sp.id.clone()) });
    }
    if let Some(sp) = s.model.active_space() {
        for t in &sp.tabs {
            let name = rundr_core::model::Model::tab_name(sp, t);
            out.push(Entry { title: format!("Go to tab {name}"), kind: "Tab", about: "", pick: Pick::Tab(t.id.clone()) });
        }
    }
    for a in s.agent_order() {
        let name = s.live.get(&a).and_then(|r| r["program"]["name"].as_str()).unwrap_or("agent");
        let space = s.model.pane_of(&a).and_then(|p| s.model.space_of(&p)).map(|sp| s.model.space_name(sp, &home)).unwrap_or_default();
        out.push(Entry { title: format!("Agent {name} \u{b7} {space}"), kind: "Agent", about: "", pick: Pick::Agent(a) });
    }
    out
}

impl Rundr {
    /// Chooses an entry: the palette closes, then it runs.
    pub fn choose_palette(&mut self, pick: Pick, tx: &mut Tx) {
        self.close_overlay();
        match pick {
            Pick::Action(a) => self.run_action(&a, tx),
            Pick::Space(id) => self.run("space.select", serde_json::json!({ "id": id }), tx),
            Pick::Tab(id) => self.run("tab.select", serde_json::json!({ "id": id }), tx),
            Pick::Agent(a) => self.run("agent.focus", serde_json::json!({ "terminal": a }), tx),
        }
    }

    fn palette_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let shown = filter(&entries(self), &self.palette.edit.text);
        match ev.key {
            Key::Escape => {
                self.close_overlay();
                true
            }
            Key::Down => {
                self.palette.active = (self.palette.active + 1) % shown.len().max(1);
                true
            }
            Key::Up => {
                self.palette.active = (self.palette.active + shown.len().max(1) - 1) % shown.len().max(1);
                true
            }
            Key::Enter => {
                let all = entries(self);
                if let Some(e) = shown.get(self.palette.active).map(|&i| all[i].clone()) {
                    self.choose_palette(e.pick, tx);
                }
                true
            }
            _ => false,
        }
    }
}

const MAX_ROWS: usize = 12;
/// A row with a one-line description under its title is taller than one without.
const ROW: f32 = 32.0;
const ROW_WITH_ABOUT: f32 = 46.0;

pub fn build(s: &Rundr, _cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let all = entries(s);
    let shown = filter(&all, &s.palette.edit.text);
    let active = s.palette.active.min(shown.len().saturating_sub(1));
    let input = TextInput::new(&s.palette.edit)
        .placeholder("Type a command\u{2026}")
        .label("Command palette")
        .leading_icon(&ic::MAGNIFYING_GLASS)
        .large()
        .on_edit(|s: &mut Rundr| &mut s.palette.edit)
        .on_change(|s: &mut Rundr, _tx: &mut Tx| s.palette.active = 0)
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.palette_key(ev, tx))
        .build(k)
        .key("palette-input");
    let rows = shown.iter().enumerate().map(|(n, &i)| {
        let e = &all[i];
        let action = match &e.pick {
            Pick::Action(a) => Some(a.as_str()),
            _ => None,
        };
        let label = action.and_then(|a| s.keymap.label_for(a));
        let pick = e.pick.clone();
        let mut r = row()
            .key(format!("palette-row-{n}"))
            .w_full()
            .h(if e.about.is_empty() { ROW } else { ROW_WITH_ABOUT })
            .px(10.0)
            .gap(8.0)
            .center_y()
            .radius(6.0)
            .fill(if n == active { c.layer_02 } else { rune::Color::TRANSPARENT })
            .hover(c.hover)
            .role("button")
            .label(e.title.clone())
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.choose_palette(pick.clone(), tx));
        let mut words = col().gap(1.0).min_w(0.0).grow(1.0).child(text(e.title.clone()).font(k.ty.ui).color(c.text_base).truncate());
        if !e.about.is_empty() {
            words = words.child(text(e.about).font(k.ty.small).color(c.text_faint).truncate());
        }
        r = r.child(words);
        if e.kind != "Command" {
            r = r.child(text(e.kind).font(k.ty.small).color(c.text_faint));
        }
        if let Some(label) = label {
            r = r.child(Keybind::new(&keycaps(&label)).build(k));
        }
        r
    });
    let list = col().key("palette-list").w_full().max_h(MAX_ROWS as f32 * (ROW + ROW_WITH_ABOUT) / 2.0).min_h(0.0).gap(0.0).scroll(ScrollSpec { stick_bottom: false }).children(rows);
    let empty = shown.is_empty().then(|| el().key("palette-empty").px(10.0).py(10.0).child(text("Nothing matches.").font(k.ty.ui).color(c.text_muted)));
    let card = col()
        .key("palette")
        .w(560.0)
        .padding(8.0)
        .gap(6.0)
        .radius(k.radius.lg)
        .fill(c.surface_raised)
        .border(1.0, c.border_base)
        .role("dialog")
        .label("Command palette")
        .modal(true, |s: &mut Rundr| s.close_overlay())
        .child(input)
        .child(list)
        .children(empty);
    layer.push(
        col()
            .key("palette-scrim")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .items_center()
            .pt(72.0)
            .fill(c.scrim)
            .on_press(|s: &mut Rundr| s.close_overlay())
            .child(card),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str) -> Entry {
        Entry { title: title.into(), kind: "Command", about: "", pick: Pick::Action(title.into()) }
    }

    #[test]
    fn prefixes_beat_word_starts_beat_substrings_beat_letters_in_order() {
        let entries = [entry("Close pane"), entry("Split right"), entry("New space"), entry("Zoom pane"), entry("Settings")];
        let names = |q: &str| filter(&entries, q).into_iter().map(|i| entries[i].title.as_str()).collect::<Vec<_>>();
        assert_eq!(names("sp"), ["Split right", "New space", "Close pane"], "prefix, a word's start, then letters in order");
        assert_eq!(names("pane"), ["Close pane", "Zoom pane"]);
        assert_eq!(names("ttin"), ["Settings"], "inside a word");
        assert_eq!(names("zp"), ["Zoom pane"], "letters in order");
        assert_eq!(names("xyz"), Vec::<&str>::new());
        assert_eq!(names("").len(), 5, "an empty query lists everything in the table's order");
    }

    #[test]
    fn typing_is_case_blind_and_ignores_the_edges() {
        assert_eq!(score("Split right", "  SPLIT "), Some(1));
        assert_eq!(score("Split right", "right"), Some(2));
    }
}
