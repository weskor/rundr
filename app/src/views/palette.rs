//! The command palette: every command by name with its key, plus the spaces, tabs and agents to jump to, in OpenCode's list look (`opencode-ui`'s `popover::LIST`:
//! a 12 pt surface, a 36 pt search row over a half-point rule, 32 pt rows 6 pt in with 6 pt corners, group headers, the keys as caps at the row's end), like
//! the Changes view's file palette. Type to filter, arrows to choose, Return to run, Escape to close.
//!
//! The ranking is OpenCode's: `opencode-search`'s `fuzzysort` (fuzzysort 3.0.2, the matcher Desktop's lists filter with, ported line for line), so a query finds
//! what OpenCode's finds and ranks it the same. Before anything is typed the commands last run come first, under "Recent".

use super::keycaps;
use crate::change::next::files::{LIST_MAX, SEARCH_ROW, WIDTH, place};
use crate::overlay::machine::Kind;
use crate::state::Rundr;
use opencode_search::fuzzysort::{self, Target};
use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST, List, Opt};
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
    let targets: Vec<[Target; 1]> = entries.iter().map(|e| [Target::new(&e.title)]).collect();
    let objects: Vec<&[Target]> = targets.iter().map(|t| t.as_slice()).collect();
    fuzzysort::go(query, &objects)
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
    // Every row of the Settings page, "Settings: <row>": it opens the page at the row, scrolled to it and lit.
    out.extend(crate::settings_page::reveal::palette_entries().into_iter().map(|(title, action)| Entry { title, kind: "Setting", about: "", pick: Pick::Action(action) }));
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

pub fn build(s: &Rundr, k: &Kit, layer: &mut Vec<El>) {
    let p: &'static Pal = crate::theme::pal(k.dark);
    let all = entries(s);
    let shown = visible(&all, &s.palette.edit.text, &s.ui.recent);
    let active = s.palette.active.min(shown.len().saturating_sub(1));
    let field = popover::search_field(p, "palette-input", &s.palette.edit, "Type a command\u{2026}")
        .label("Command palette")
        .on_edit(|s: &mut Rundr| &mut s.palette.edit)
        .on_input_change(|s: &mut Rundr, _tx: &mut Tx| s.palette.active = 0)
        .on_input_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.palette_key(ev, tx));
    let mut list = List::new("palette-rows", LIST);
    let mut group = "";
    for (n, r) in shown.iter().enumerate() {
        if r.group != group {
            group = r.group;
            list.header(p, format!("palette-group-{}", r.group.to_lowercase()), r.group);
        }
        list.row(entry(s, p, k, &all[r.entry], n, n == active));
    }
    if shown.is_empty() {
        list.other(row().key("palette-empty").h(LIST.row_h).px(LIST.pad_l).center_y().child(text("Nothing matches.").font(UI).color(p.muted).key("empty-text")), LIST.row_h);
    }
    let win = crate::change::next::dialogs::window(s);
    let (top, max_h) = place(win);
    // In a narrow window the palette is a sheet from the bottom edge (`opencode_ui::sheet`, as the dialogs are): the list is as tall as the sheet leaves
    // (three quarters of the window, less its handle, its foot and the search row).
    let narrow = crate::narrow::is(s);
    let list_h = if narrow { (win[1] * 0.75).min(win[1] - 16.0) - 40.0 - SEARCH_ROW } else { max_h - SEARCH_ROW };
    let content = rune::col()
        .key("palette-content")
        .w_full()
        .shrink()
        .min_h(0.0)
        .child(popover::search_row(p, "palette-search", field, Vec::new()))
        .child(crate::scrolls::bar(p, list.build("palette-list", list_h.clamp(LIST.row_h, LIST_MAX))));
    if narrow {
        layer.extend(opencode_ui::sheet::sheet::<Rundr>(p, "palette-sheet", false, 0.0, win[1], content, |s: &mut Rundr, _tx: &mut Tx| s.cancel_overlay(Kind::Palette)));
        return;
    }
    let surface = popover::surface::<Rundr>(p, LIST, "palette", "Command palette")
        .role("dialog")
        .w((win[0] - 2.0 * crate::change::next::files::EDGE).clamp(0.0, WIDTH))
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
    fn a_prefix_beats_a_word_start_of_a_title_as_long_and_a_word_start_beats_the_middle_of_a_word() {
        // Titles of one length: the match at the title's start wins ("Split pane"), though the table has it second.
        assert_eq!(names(&[entry("Next split"), entry("Split pane")], "spl"), ["Split pane", "Next split"]);
        // "pan" begins "pane" in "Zoom pane" and is inside "Expand all".
        assert_eq!(names(&[entry("Expand all"), entry("Zoom pane")], "pan"), ["Zoom pane", "Expand all"]);
    }

    #[test]
    fn the_exact_title_is_first_then_titles_that_begin_with_it_then_the_ones_that_only_contain_it() {
        assert_eq!(names(&[entry("Open settings"), entry("Settings page"), entry("Settings")], "settings"), ["Settings", "Settings page", "Open settings"]);
        assert_eq!(names(&[entry("Open settings"), entry("Settings page"), entry("Settings")], "SETTINGS "), ["Settings", "Settings page", "Open settings"], "case and the edges do not matter");
    }

    #[test]
    fn titles_that_match_equally_come_in_one_fixed_order_which_is_not_the_tables() {
        // "tab" sits at the same place in titles of one length, so these are equal matches. fuzzysort's results come off its binary heap (a min-heap on the score,
        // emptied into the result from the back): a tie comes out in the table's reverse order, as OpenCode's own palette lists it, and with four of them the heap
        // moves the third and fourth about. The old rule, the table's order among equals, is not kept: `opencode-search` returns the order and not the scores, so a
        // tie cannot be told from a lead here. What is kept is that the same list and query give the same order every time, pinned for two, three and four.
        assert_eq!(names(&[entry("Next tab"), entry("Last tab")], "tab"), ["Last tab", "Next tab"]);
        assert_eq!(names(&[entry("Next tab"), entry("Last tab"), entry("Back tab")], "tab"), ["Back tab", "Last tab", "Next tab"]);
        let four = [entry("Next tab"), entry("Last tab"), entry("Back tab"), entry("Hide tab")];
        for _ in 0..3 {
            assert_eq!(names(&four, "tab"), ["Back tab", "Hide tab", "Last tab", "Next tab"]);
        }
        // A title that matches better is ahead of the tie whatever its place in the table.
        assert_eq!(names(&[entry("Next tab"), entry("Last tab"), entry("Tab")], "tab"), ["Tab", "Last tab", "Next tab"]);
    }

    #[test]
    fn typing_is_case_blind_and_ignores_the_edges() {
        let entries = [entry("Close pane"), entry("Split right")];
        assert_eq!(names(&entries, "  SPLIT "), ["Split right"]);
        assert_eq!(names(&entries, "RIGHT"), ["Split right"]);
    }

    fn of(kind: &'static str, title: &str, pick: Pick) -> Entry {
        Entry { title: title.into(), kind, about: "", pick }
    }

    #[test]
    fn the_commands_last_run_head_the_empty_list_and_a_typed_query_groups_the_matches() {
        let all = [
            of("Command", "New space", Pick::Action("space.new".into())),
            of("Command", "Next tab", Pick::Action("tab.next".into())),
            of("Command", "Close tab", Pick::Action("tab.close".into())),
            of("Space", "Go to space New project", Pick::Space("sp2".into())),
            of("Tab", "Go to tab build", Pick::Tab("t3".into())),
        ];
        let recent = ["tab.close".to_owned(), "gone.command".to_owned(), "space.new".to_owned()];
        let listed: Vec<(&str, &str)> = visible(&all, "", &recent).iter().map(|r| (r.group, all[r.entry].title.as_str())).collect();
        assert_eq!(
            listed,
            [("Recent", "Close tab"), ("Recent", "New space"), ("Commands", "Next tab"), ("Spaces", "Go to space New project"), ("Tabs", "Go to tab build")],
            "recent first, newest first, a command that is no more is skipped, and a recent one is not listed twice"
        );
        // Typed: no recent group (a recent command is listed where it matches, like any other), a command and a space that both match each in their own group.
        let typed = |q: &str| -> Vec<(&str, &str)> { visible(&all, q, &recent).iter().map(|r| (r.group, all[r.entry].title.as_str())).collect() };
        assert_eq!(typed("new"), [("Commands", "New space"), ("Spaces", "Go to space New project")]);
        assert_eq!(typed("tab"), [("Commands", "Next tab"), ("Commands", "Close tab"), ("Tabs", "Go to tab build")], "the shorter title of equal matches first; a group's rows stay together");
        // The groups come in the order of their best row, and a group's rows are whole: "Go to tab build" is the shorter of the two prefixes, so Tabs lead.
        assert_eq!(typed("go to"), [("Tabs", "Go to tab build"), ("Spaces", "Go to space New project")]);
        assert_eq!(typed("project"), [("Spaces", "Go to space New project")]);
        assert_eq!(typed("zzz"), []);
    }
    // ---- drawn, in process --------------------------------------------------------------------------------------------------------------

    use crate::state::Host;
    use rune::{AppSpec, Env, Mods, Runtime};

    fn no_state() -> Rundr {
        unreachable!("the window under test is given its state")
    }

    /// The palette scene (two panes, the palette open), drawn at `size` over a folder of its own for ui.json.
    fn opened(name: &str, size: (f32, f32)) -> (Runtime<Rundr>, crate::tmp::Tmp) {
        let home = crate::tmp::Tmp::new(&format!("palette-{name}"));
        crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
        let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
        let mut s = Rundr::new(Host { handle: app.handle() });
        let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == "palette").expect("the palette scene");
        build(&mut s);
        let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
        let mut rt = Runtime::with_text(s, crate::views::view, size, Env::new(true, 1.0), text);
        frames(&mut rt, 4);
        (rt, home)
    }

    fn frames(rt: &mut Runtime<Rundr>, n: usize) {
        for _ in 0..n {
            rt.frame(1.0 / 60.0);
        }
    }

    fn element(rt: &Runtime<Rundr>, key: &str) -> Option<rune::ElementInfo> {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting)
    }

    fn press(rt: &mut Runtime<Rundr>, key: Key) {
        let ev = KeyEvent { key, mods: Mods::default() };
        rt.update(|s, tx| {
            s.palette_key(&ev, tx);
        });
        frames(rt, 3);
    }

    /// The titles listed, in order, with the group each is under.
    fn listed(rt: &Runtime<Rundr>) -> Vec<(String, String)> {
        let mut rows: Vec<(f32, String, String)> = Vec::new();
        for e in rt.elements().iter().filter(|e| !e.exiting) {
            let Some(key) = e.key.as_deref() else { continue };
            if key.starts_with("palette-group-") {
                rows.push((e.rect[1], "header".into(), key.trim_start_matches("palette-group-").to_owned()));
            } else if key.starts_with("palette-row-") && !key["palette-row-".len()..].contains('/') {
                rows.push((e.rect[1], "row".into(), e.label.clone().unwrap_or_default()));
            }
        }
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut group = String::new();
        let mut out = Vec::new();
        for (_, kind, what) in rows {
            if kind == "header" {
                group = what;
            } else {
                out.push((group.clone(), what));
            }
        }
        out
    }

    #[test]
    fn the_palette_is_opencodes_list_a_twelve_point_surface_with_the_search_row_group_headers_thirty_two_point_rows_and_the_keys_as_caps() {
        let (rt, _home) = opened("look", (1280.0, 800.0));
        let surface = element(&rt, "palette").expect("the palette");
        assert_eq!(surface.radius, 12.0, "OpenCode's list surface: 6 pt inset and 6 pt rows inside it");
        assert!(surface.rect[2] <= 560.0 && surface.rect[2] > 500.0, "{:?}", surface.rect);
        assert!(element(&rt, "palette-search").is_some() && element(&rt, "palette-input").is_some_and(|f| f.focused || f.focusable), "a search row with the field in it");
        assert!(element(&rt, "palette-group-commands").is_some(), "the commands are under a group header");
        let first = element(&rt, "palette-row-0").unwrap();
        let second = element(&rt, "palette-row-1").unwrap();
        assert_eq!((first.rect[3], second.rect[3]), (32.0, 32.0), "rows are 32 pt");
        assert_eq!(second.rect[1] - (first.rect[1] + first.rect[3]), 2.0, "2 pt apart");
        let inside = |rt: &Runtime<Rundr>, row: &str, key: &str| rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && e.path.contains(&format!("/{row}/")));
        assert!(inside(&rt, "palette-row-0", "about"), "the lit row says what the command does");
        assert!(!inside(&rt, "palette-row-1", "about"), "the others stay as quiet as OpenCode's list");
        // New space has its key: the caps are at the row's end.
        assert!(inside(&rt, "palette-row-0", "keys"), "the keys of New space are caps at the row's end");
    }

    #[test]
    fn typing_narrows_the_rows_to_what_fuzzysort_finds_the_arrows_wrap_and_enter_runs_the_lit_row_and_remembers_it() {
        let (mut rt, home) = opened("typed", (1280.0, 800.0));
        let all = listed(&rt).len();
        rt.update(|s, _| {
            s.palette.edit = TextEdit::new("zoom pane");
            s.palette.active = 0;
        });
        frames(&mut rt, 3);
        let narrowed = listed(&rt);
        assert!(narrowed.len() < all && narrowed.first().is_some_and(|(g, t)| g == "commands" && t == "Zoom pane"), "{narrowed:?}");
        // The arrows move the lit row and wrap; the lit row is the one with the fill.
        let lit = |rt: &Runtime<Rundr>| rt.state.palette.active;
        press(&mut rt, Key::Down);
        let after_down = lit(&rt);
        for _ in 0..narrowed.len() {
            press(&mut rt, Key::Down);
        }
        assert_eq!(lit(&rt), after_down, "going round the whole list comes back");
        press(&mut rt, Key::Up);
        press(&mut rt, Key::Up);
        // Enter runs the first match, closes the palette and remembers the command.
        rt.update(|s, _| s.palette.active = 0);
        press(&mut rt, Key::Enter);
        assert!(rt.state.overlays.is_empty(), "the palette closed");
        assert_eq!(rt.state.ui.recent, ["pane.zoom"]);
        assert!(std::fs::read_to_string(home.join("ui.json")).unwrap().contains("pane.zoom"), "kept in ui.json");
        // Opened again with nothing typed, that command is first, under Recent, and is not listed again below.
        rt.update(|s, tx| {
            s.run("app.palette", serde_json::Value::Null, tx);
        });
        frames(&mut rt, 4);
        let again = listed(&rt);
        assert_eq!(again[0], ("recent".to_owned(), "Zoom pane".to_owned()), "{:?}", &again[..3]);
        assert_eq!(again.iter().filter(|(_, t)| t == "Zoom pane").count(), 1);
    }

    /// The texts of row `n` (key, text, rect), by the elements inside it.
    fn words_of(rt: &Runtime<Rundr>, n: usize) -> Vec<(String, String, [f32; 4])> {
        let inside = format!("/palette-row-{n}/");
        rt.elements().iter().filter(|e| !e.exiting && e.role == "text" && e.path.contains(&inside)).filter_map(|e| Some((e.key.clone().unwrap_or_default(), e.text.clone()?, e.rect))).collect()
    }

    #[test]
    fn the_lit_row_says_what_the_command_does_in_its_own_words_never_the_help_of_the_command_and_never_squeezes_the_name() {
        let (mut rt, _home) = opened("about", (1280.0, 800.0));
        let all = entries(&rt.state);
        let shown = visible(&all, "", &rt.state.ui.recent);
        let mut said = 0;
        for (n, r) in shown.iter().enumerate() {
            let e = &all[r.entry];
            rt.update(|s, _| s.palette.active = n);
            frames(&mut rt, 2);
            let lit = words_of(&rt, n);
            let about: Vec<&(String, String, [f32; 4])> = lit.iter().filter(|(k, ..)| k == "about").collect();
            let help = match &e.pick {
                Pick::Action(a) => crate::commands::parse_action(a).unwrap().0.about,
                _ => "",
            };
            if e.about.is_empty() {
                assert!(about.is_empty(), "{}: nothing to say, so nothing is said: {about:?}", e.title);
                continue;
            }
            let [(_, words, rect)] = about.as_slice() else { panic!("{}: the lit row has its description: {lit:?}", e.title) };
            assert_eq!(words, e.about, "{}", e.title);
            assert!(help.is_empty() || !words.contains(help) && !help.contains(words.as_str()), "{}: the command's help is on the row: {words}", e.title);
            // The name is whole, and the description is after it and ends before the keys (or the row's end).
            let title = lit.iter().find(|(_, t, _)| *t == e.title).unwrap_or_else(|| panic!("{}: its name is on the row: {lit:?}", e.title));
            let row = element(&rt, &row_key(n)).unwrap().rect;
            assert!(title.2[0] + title.2[2] <= rect[0] + 0.01, "{}: the description starts after the name: {:?} {:?}", e.title, title.2, rect);
            assert!(rect[0] + rect[2] <= row[0] + row[2] + 0.01, "{}: and ends inside the row", e.title);
            let caps = rt.elements().into_iter().find(|k| !k.exiting && k.key.as_deref() == Some("keys") && k.path.contains(&format!("/palette-row-{n}/")));
            if let Some(keys) = caps {
                assert!(rect[0] + rect[2] <= keys.rect[0] + 0.01, "{}: the description does not run under the keys", e.title);
            }
            // The name is as wide lit as it is when the row is not lit: the description gave way, the name did not.
            rt.update(|s, _| s.palette.active = if n == 0 { 1 } else { 0 });
            frames(&mut rt, 2);
            let unlit = words_of(&rt, n);
            let quiet = unlit.iter().find(|(_, t, _)| *t == e.title).unwrap();
            assert_eq!(quiet.2[2], title.2[2], "{}: the name keeps its width when it is lit", e.title);
            said += 1;
        }
        assert!(said >= 40, "most commands say something: {said} of {}", shown.len());
    }

    #[test]
    fn typing_split_down_lights_a_row_with_a_plain_sentence_and_no_command_help_anywhere_on_the_palette() {
        let (mut rt, _home) = opened("split-down", (1280.0, 800.0));
        rt.update(|s, _| {
            s.palette.edit = TextEdit::new("split down");
            s.palette.active = 0;
        });
        frames(&mut rt, 4);
        let lit = words_of(&rt, 0);
        assert!(lit.iter().any(|(_, t, _)| t == "Split down"), "{lit:?}");
        assert_eq!(lit.iter().find(|(k, ..)| k == "about").map(|(_, t, _)| t.as_str()), Some("A new terminal below this one"));
        let on_the_palette: Vec<String> = rt.elements().iter().filter(|e| !e.exiting && e.path.contains("/palette/")).filter_map(|e| e.text.clone()).collect();
        assert!(!on_the_palette.is_empty());
        for text in &on_the_palette {
            assert!(!text.contains("default") && !text.contains('"') && !text.contains("pane.split") && !text.contains("terminal."), "command help on the palette: {text}");
        }
    }
}
