//! The command palette: every command by name with its key, plus the spaces, tabs and agents to jump to, in OpenCode's list look (`opencode-ui`'s `popover::LIST`:
//! a 12 pt surface, a 36 pt search row over a half-point rule, 32 pt rows 6 pt in with 6 pt corners, group headers, the keys as caps at the row's end), like
//! the Changes view's file palette. Type to filter, arrows to choose, Return to run, Escape to close.
//!
//! The ranking is OpenCode's: `opencode-search`'s `fuzzysort` (fuzzysort 3.0.2, the matcher Desktop's lists filter with, ported line for line), so a query finds
//! what OpenCode's finds and ranks it the same. Before anything is typed the commands last run come first, under "Recent".

use rundr_ui::widgets::keycaps;
use rundr_ui::quick_open::{LIST_MAX, SEARCH_ROW, WIDTH, place};
use crate::overlay::machine::Kind;
use crate::state::Rundr;
use opencode_search::fuzzysort::{self, Target};
use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST, Opt};
use opencode_ui::style::UI;
use rune::{Color, El, Key, KeyEvent, TextEdit, Tx, row, text};
use rune_kit::{Keybind, Kit};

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
    /// What a command does in a few plain words (`palette_about`), shown on the lit row; empty where its name says it, and for the rest.
    pub about: &'static str,
    pub pick: Pick,
}

pub struct PaletteState {
    pub edit: TextEdit,
    /// The row the keys are on, counted over the rows as listed (headers are not rows).
    pub active: usize,
}

impl Default for PaletteState {
    fn default() -> Self {
        let mut edit = TextEdit::new("");
        edit.focused = true;
        PaletteState { edit, active: 0 }
    }
}

/// How many commands the palette remembers as recent.
const RECENT: usize = 5;

/// The entries matching `query`, best first (the table's order for an empty query): OpenCode's fuzzysort over the titles.
pub fn filter(entries: &[Entry], query: &str) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() {
        return (0..entries.len()).collect();
    }
    let targets = targets_of(entries);
    let objects: Vec<&[Target]> = targets.iter().map(|t| t.as_slice()).collect();
    fuzzysort::go(query, &objects)
}

type Targets = std::rc::Rc<Vec<[Target; 1]>>;

thread_local! {
    /// The entries' titles as the matcher keeps them (lower-cased, split into words): made once for a list of entries, not on each keystroke.
    static TARGETS: std::cell::RefCell<Option<(u64, Targets)>> = const { std::cell::RefCell::new(None) };
}

fn targets_of(entries: &[Entry]) -> Targets {
    let version = hash_of(entries, "", &[]);
    if let Some(kept) = TARGETS.with_borrow(|t| t.as_ref().filter(|(v, _)| *v == version).map(|(_, t)| t.clone())) {
        return kept;
    }
    let made = std::rc::Rc::new(entries.iter().map(|e| [Target::new(&e.title)]).collect::<Vec<_>>());
    TARGETS.with_borrow_mut(|t| *t = Some((version, made.clone())));
    made
}

/// The group an entry is listed under.
fn group_of(kind: &str) -> &'static str {
    match kind {
        "Command" => "Commands",
        "Space" => "Spaces",
        "Tab" => "Tabs",
        "Setting" => "Settings",
        _ => "Agents",
    }
}

/// One listed row: the entry it is, and the group it is listed under.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub group: &'static str,
    pub entry: usize,
}

/// The rows as listed. Typed: the matches, best first, grouped by the group of the best match of each and ranked within it. Empty: "Recent" (the commands last
/// run, newest first, that are still commands), then each group in the table's order.
pub fn visible(entries: &[Entry], query: &str, recent: &[String]) -> Vec<Shown> {
    let typed = !query.trim().is_empty();
    let mut rows: Vec<Shown> = Vec::new();
    if !typed {
        for action in recent {
            if let Some(entry) = entries.iter().position(|e| matches!(&e.pick, Pick::Action(a) if a == action)) {
                rows.push(Shown { group: "Recent", entry });
            }
        }
    }
    for entry in filter(entries, query) {
        // The settings' rows are found by typing; an empty palette lists the commands, not forty rows of the page.
        if !typed && entries[entry].kind == "Setting" {
            continue;
        }
        let kept = !typed && rows.iter().any(|r| r.group == "Recent" && r.entry == entry);
        if !kept {
            rows.push(Shown { group: group_of(entries[entry].kind), entry });
        }
    }
    // A group's rows together, the groups in the order their best row came.
    let mut order: Vec<&'static str> = Vec::new();
    for r in &rows {
        if !order.contains(&r.group) {
            order.push(r.group);
        }
    }
    rows.sort_by_key(|r| order.iter().position(|g| *g == r.group));
    rows
}

/// Everything the palette can run now.
pub fn entries(s: &Rundr) -> Vec<Entry> {
    let mut out: Vec<Entry> = crate::commands::palette_entries()
        .into_iter()
        .map(|(title, action)| {
            let about = super::palette_about::about(&action);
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
    // A stress scene's own commands (`scenes::perf`): none in a window.
    #[cfg(feature = "dev")]
    out.extend((0..crate::scenes::perf::palette_extra()).map(|i| Entry { title: format!("Go to space {i}: project {}", i * 7 % 1013), kind: "Command", about: "", pick: Pick::Action("space.next".to_owned()) }));
    // Every row of the Settings page, "Settings: <row>": it opens the page at the row, scrolled to it and lit.
    out.extend(rundr_feature_settings::reveal::palette_entries::<crate::state::Rundr>().into_iter().map(|(title, action)| Entry { title, kind: "Setting", about: "", pick: Pick::Action(action) }));
    out
}

impl Rundr {
    /// Chooses an entry: the palette closes, then it runs. A command is remembered as the latest one run.
    pub fn choose_palette(&mut self, pick: Pick, tx: &mut Tx) {
        self.finish_overlay(Kind::Palette);
        match pick {
            Pick::Action(a) => {
                self.ui.recent.retain(|r| r != &a);
                self.ui.recent.insert(0, a.clone());
                self.ui.recent.truncate(RECENT);
                self.save_ui();
                self.run_action(&a, tx);
            }
            Pick::Space(id) => self.run("space.select", serde_json::json!({ "id": id }), tx),
            Pick::Tab(id) => self.run("tab.select", serde_json::json!({ "id": id }), tx),
            Pick::Agent(a) => self.run("agent.focus", serde_json::json!({ "terminal": a }), tx),
        }
    }

    /// A key typed in the search field: Escape closes, Enter runs the lit row, the arrows (and ctrl-n and ctrl-p) move it, wrapping, PageUp and PageDown (and Home and
    /// End with an empty field) jump, as the file palette's do. Whether it was taken.
    fn palette_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.palette.edit.is_composing() {
            return false;
        }
        let all = entries(self);
        let shown = visible(&all, &self.palette.edit.text, &self.ui.recent);
        let active = self.palette.active.min(shown.len().saturating_sub(1));
        if ev.key == Key::Escape {
            self.cancel_overlay(Kind::Palette);
            return true;
        }
        if ev.mods.alt || ev.mods.logo {
            return false;
        }
        if ev.key == Key::Enter {
            if !tx.key_repeat() && let Some(r) = shown.get(active) {
                let pick = all[r.entry].pick.clone();
                self.choose_palette(pick, tx);
            }
            return true;
        }
        let control = ev.mods.ctrl && !ev.mods.shift;
        let empty = self.palette.edit.text.is_empty();
        let page = (LIST_MAX / LIST.row_h) as isize - 1;
        let step: isize = match &ev.key {
            Key::PageDown | Key::PageUp | Key::Home | Key::End if ev.mods.cmd || ev.mods.ctrl || ev.mods.shift => return false,
            Key::PageDown => page,
            Key::PageUp => -page,
            Key::End if empty => isize::MAX,
            Key::Home if empty => isize::MIN,
            Key::Down if !ev.mods.cmd && !ev.mods.ctrl => 1,
            Key::Up if !ev.mods.cmd && !ev.mods.ctrl => -1,
            Key::Text(c) if control && c == "n" => 1,
            Key::Text(c) if control && c == "p" => -1,
            Key::Command('n') if control => 1,
            Key::Command('p') if control => -1,
            _ => return false,
        };
        if shown.is_empty() {
            return true;
        }
        let now = active as isize;
        // The arrows loop; the jumps stop at the ends.
        let to = if step.unsigned_abs() == 1 { (now + step).rem_euclid(shown.len() as isize) } else { now.saturating_add(step).clamp(0, shown.len() as isize - 1) } as usize;
        self.palette.active = to;
        tx.scroll_into_view(row_key(to));
        true
    }
}

fn row_key(n: usize) -> String {
    format!("palette-row-{n}")
}

/// One row: the command's name, what it does after it (muted, on the lit row only, so the list stays as quiet as OpenCode's), its keys as caps at the end.
fn entry(s: &Rundr, p: &Pal, k: &Kit, e: &Entry, n: usize, lit: bool) -> El {
    let action = match &e.pick {
        Pick::Action(a) => Some(a.as_str()),
        _ => None,
    };
    let mut opt = Opt::new(row_key(n), e.title.clone()).role("option").active(lit);
    if lit && !e.about.is_empty() {
        // At most 280 wide, so the name is never what is squeezed: the description gives way to it.
        opt = opt.after(text(e.about).key("about").font(UI).color(p.muted).shrink().min_w(0.0).max_w(280.0).truncate());
    }
    if let Some(label) = action.and_then(|a| s.keymap.label_for(a)) {
        opt = opt.trailing(Keybind::new(&keycaps(&label)).build(k).key("keys"));
    }
    let pick = e.pick.clone();
    popover::option_tx::<Rundr>(p, LIST, opt, move |s: &mut Rundr, _tx: &mut Tx| s.palette.active = n, move |s: &mut Rundr, tx: &mut Tx| s.choose_palette(pick.clone(), tx))
        .fill(if lit { p.row_active } else { Color::TRANSPARENT })
}

/// One line of the list: a group's title, or the row `shown[n]`.
#[derive(Clone, Copy)]
enum Line {
    Head(&'static str),
    Row(usize),
}

/// What the palette lists for a query: the entries, the rows as listed and the lines they make, found once and kept while none of the three (the entries, the query, the recent commands) changes.
/// Ranking every entry takes a few milliseconds when there are thousands, and nothing about a frame (a toast, a status, a hover) changes the answer.
struct Rows {
    all: Vec<Entry>,
    shown: Vec<Shown>,
    lines: Vec<Line>,
    /// The height of the list with every line in.
    height: f32,
    /// Changes whenever the lines' keys do, so layout does not ask for each row's key again.
    version: u64,
}

thread_local! {
    static ROWS: std::cell::RefCell<Option<(u64, std::rc::Rc<Rows>)>> = const { std::cell::RefCell::new(None) };
}

fn hash_of(all: &[Entry], query: &str, recent: &[String]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    query.trim().hash(&mut h);
    recent.hash(&mut h);
    for e in all {
        e.title.hash(&mut h);
        e.kind.hash(&mut h);
    }
    h.finish()
}

fn rows_for(all: Vec<Entry>, query: &str, recent: &[String]) -> std::rc::Rc<Rows> {
    let version = hash_of(&all, query, recent);
    if let Some(kept) = ROWS.with_borrow(|r| r.as_ref().filter(|(v, _)| *v == version).map(|(_, rows)| rows.clone())) {
        return kept;
    }
    let shown = visible(&all, query, recent);
    let mut lines = Vec::with_capacity(shown.len() + 4);
    let mut group = "";
    let mut height = 2.0 * LIST.inset;
    for (n, r) in shown.iter().enumerate() {
        if r.group != group {
            group = r.group;
            let top = if lines.is_empty() { (LIST.head - LIST.inset).max(0.0) } else { LIST.head };
            height += top + popover::HEADER_H + if lines.is_empty() { 0.0 } else { LIST.row_gap };
            lines.push(Line::Head(r.group));
        }
        height += LIST.row_h + if lines.is_empty() { 0.0 } else { LIST.row_gap };
        lines.push(Line::Row(n));
    }
    let rows = std::rc::Rc::new(Rows { all, shown, lines, height, version });
    ROWS.with_borrow_mut(|r| *r = Some((version, rows.clone())));
    rows
}

pub fn build(s: &Rundr, k: &Kit, layer: &mut Vec<El>) {
    let p: &'static Pal = rundr_ui::theme::pal(k.dark);
    // The rows are built later, in layout, so they hold the theme's kit and not the caller's.
    let k: &'static Kit = rundr_ui::theme::kit(k.dark);
    let rows = rows_for(entries(s), &s.palette.edit.text, &s.ui.recent);
    let field = popover::search_field(p, "palette-input", &s.palette.edit, "Type a command\u{2026}")
        .label("Command palette")
        .on_edit(|s: &mut Rundr| &mut s.palette.edit)
        .on_input_change(|s: &mut Rundr, _tx: &mut Tx| s.palette.active = 0)
        .on_input_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.palette_key(ev, tx));
    // Only the rows in and near the view are built and laid out (`virtual_rows`): a list of thousands costs what a screenful does.
    let list = if rows.shown.is_empty() {
        rune::col().key("palette-rows").w_full().padding(LIST.inset).child(row().key("palette-empty").h(LIST.row_h).px(LIST.pad_l).center_y().child(text("Nothing matches.").font(UI).color(p.muted).key("empty-text")))
    } else {
        let (keys, build) = (rows.clone(), rows.clone());
        rune::col()
            .key("palette-rows")
            .w_full()
            .padding(LIST.inset)
            .gap(LIST.row_gap)
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                rows.lines.len(),
                LIST.row_h,
                move |_: &Rundr, i| std::borrow::Cow::Owned(match keys.lines[i] {
                    Line::Head(group) => format!("palette-group-{}", group.to_lowercase()),
                    Line::Row(n) => row_key(n),
                }),
                move |s: &Rundr, i| match build.lines[i] {
                    Line::Head(group) => {
                        let top = if i == 0 { (LIST.head - LIST.inset).max(0.0) } else { LIST.head };
                        popover::group_header(p, LIST, format!("palette-group-{}", group.to_lowercase()), group, top)
                    }
                    Line::Row(n) => entry(s, p, k, &build.all[build.shown[n].entry], n, n == s.palette.active.min(build.shown.len().saturating_sub(1))),
                },
            )
            .virtual_rows_version(rows.version)
    };
    let list_h = rows.height;
    let win = crate::views::dialogs::window(s);
    let (top, max_h) = place(win);
    // In a narrow window the palette is a sheet from the bottom edge (`opencode_ui::sheet`, as the dialogs are): the list is as tall as the sheet leaves
    // (three quarters of the window, less its handle, its foot and the search row).
    let narrow = crate::narrow::is(s);
    let room = if narrow { (win[1] * 0.75).min(win[1] - 16.0) - 40.0 - SEARCH_ROW } else { max_h - SEARCH_ROW };
    let content = rune::col()
        .key("palette-content")
        .w_full()
        .shrink()
        .min_h(0.0)
        .child(popover::search_row(p, "palette-search", field, Vec::new()))
        .child(rundr_ui::scrolls::bar(
            p,
            opencode_ui::scroller::scroller("palette-list").hidden(rune::col().w_full().h(list_h.min(room.clamp(LIST.row_h, LIST_MAX))).shrink().min_h(0.0).scroll_fade(rune::ScrollFade::strength(8.0)), list),
        ));
    if narrow {
        layer.extend(opencode_ui::sheet::sheet::<Rundr>(p, "palette-sheet", false, 0.0, win[1], content, |s: &mut Rundr, _tx: &mut Tx| s.cancel_overlay(Kind::Palette)));
        return;
    }
    let surface = popover::surface::<Rundr>(p, LIST, "palette", "Command palette")
        .role("dialog")
        .w((win[0] - 2.0 * rundr_ui::quick_open::EDGE).clamp(0.0, WIDTH))
        .max_h(max_h)
        .shrink()
        .clip_rounded(LIST.radius())
        .modal(true, |s: &mut Rundr| s.cancel_overlay(Kind::Palette))
        .child(content);
    layer.extend(opencode_ui::widgets::modal("palette", p, surface, Some(top)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str) -> Entry {
        Entry { title: title.into(), kind: "Command", about: "", pick: Pick::Action(title.into()) }
    }

    fn names<'a>(entries: &'a [Entry], q: &str) -> Vec<&'a str> {
        filter(entries, q).into_iter().map(|i| entries[i].title.as_str()).collect()
    }

    // The order is `opencode-search`'s `fuzzysort` (fuzzysort 3.0.2: a match is scored by where its letters fall and how much of the title is left over, half of the
    // extra length counts against it), so each expectation below was worked out from that scoring, and says where it differs from the old table-order scorer.
    #[test]
    fn prefixes_beat_word_starts_beat_substrings_beat_letters_in_order() {
        let entries = [entry("Close pane"), entry("Split right"), entry("New space"), entry("Zoom pane"), entry("Settings")];
        // Both "Split right" and "New space" hold "sp" at the start of a word, and fuzzysort puts the shorter title first, so "New space" now comes before "Split right"
        // (the old scorer put every prefix of the whole title before every word start). Either way, a person typing "sp" gets the two commands that have a word
        // beginning with it, one row apart, and the one that only holds the letters in order ("Close pane") is below both.
        assert_eq!(names(&entries, "sp"), ["New space", "Split right", "Close pane"], "word starts before letters in order, the shorter title first");
        // The same, with "pane": both end in it at a word start, and the shorter title ("Zoom pane") is first; the old table order had `Close pane` first.
        assert_eq!(names(&entries, "pane"), ["Zoom pane", "Close pane"]);
        assert_eq!(names(&entries, "ttin"), ["Settings"], "inside a word");
        assert_eq!(names(&entries, "zp"), ["Zoom pane"], "letters in order");
        assert_eq!(names(&entries, "xyz"), Vec::<&str>::new());
        assert_eq!(names(&entries, ""), ["Close pane", "Split right", "New space", "Zoom pane", "Settings"], "an empty query lists everything in the table's order");
    }

    #[test]
    fn the_exact_title_is_first_then_titles_that_begin_with_it_then_the_ones_that_only_contain_it() {
        assert_eq!(names(&[entry("Open settings"), entry("Settings page"), entry("Settings")], "settings"), ["Settings", "Settings page", "Open settings"]);
        assert_eq!(names(&[entry("Open settings"), entry("Settings page"), entry("Settings")], "SETTINGS "), ["Settings", "Settings page", "Open settings"], "case and the edges do not matter");
    }

    // ---- drawn, in process --------------------------------------------------------------------------------------------------------------

    
    

}
