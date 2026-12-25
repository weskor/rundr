//! The command palette: every command by name with its key, plus the spaces, tabs and agents to jump to, in OpenCode's list look (`opencode-ui`'s `popover::LIST`:
//! a 12 pt surface, a 36 pt search row over a half-point rule, 32 pt rows 6 pt in with 6 pt corners, group headers, the keys as caps at the row's end), like
//! the Changes view's file palette. Type to filter, arrows to choose, Return to run, Escape to close.
//!
//! The ranking is OpenCode's: `opencode-search`'s `fuzzysort` (fuzzysort 3.0.2, the matcher Desktop's lists filter with, ported line for line), so a query finds
//! what OpenCode's finds and ranks it the same. Before anything is typed the agents that need you come first, then the commands last run ("Recent"), then those of the panel in front.

use crate::agents;
use rundr_ui::widgets::{KeySize, KeyTone, key_caps, key_hint};
use rundr_ui::palette_list::{Entry, Line, List, Pick, rows_for};
use rundr_ui::quick_open::{LIST_MAX, SEARCH_ROW, WIDTH, place};
use crate::overlay::machine::Kind;
use crate::state::Rundr;
use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST, Opt};
use opencode_ui::style::UI;
use rune::{Color, El, Key, KeyEvent, TextEdit, Tx, row, text};
use rune_kit::Kit;
use rundr_feature_settings::rebind;
use rundr_settings::recorder::record_words;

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

/// The command an entry is, where a key may run it: the rows that are not commands (spaces, tabs, agents, Settings rows) have no shortcut to set.
fn command_of(e: &Entry) -> Option<&str> {
    match &e.pick {
        Pick::Action(a) if e.kind == "Command" && rundr_settings::keys::catalog().keyable(a) => Some(a),
        _ => None,
    }
}

/// "Run: <name>" for each automation that is run by hand and can run in the workspace in front now: active, not waiting for review, available.
fn by_hand_entries(s: &Rundr) -> Vec<Entry> {
    let Some(a) = s.automations.as_ref() else { return Vec::new() };
    let Some(front) = rundr_feature_automations_ui::autos_workspaces(s).into_iter().next() else { return Vec::new() };
    a.client
        .list(&front.0)
        .into_iter()
        .filter(|i| i.trigger == rundr_automations::model::Trigger::Manual && i.status == rundr_automations::model::Status::Active && i.approval.is_none() && i.unavailable.is_none())
        .map(|i| Entry { title: format!("Run: {}", i.name), kind: "Automations", about: "", pick: Pick::Action(format!("automation.run:{}", i.id)) })
        .collect()
}

/// The start of the actions of the panel in front, whose commands are listed first while nothing is typed; empty while no panel is.
fn place_of(s: &Rundr) -> &'static str {
    use rundr_ui::window::Panel;
    if s.side_front(Panel::Changes).is_some() {
        "change."
    } else if s.side_front(Panel::Files).is_some() {
        "files."
    } else {
        ""
    }
}

/// How many commands the palette remembers as recent.
const RECENT: usize = 5;

/// The entries of the spaces, the shown space's tabs and the agents: what a window changes while it runs.
fn live(s: &Rundr) -> Vec<Entry> {
    let home = s.home();
    // The automations run by hand first: their group comes right after the commands'.
    let mut out: Vec<Entry> = by_hand_entries(s);
    // A space, a tab and an agent are found by their names; an agent by its task, then its space (the sidebar's row), with its state on the lit row.
    for sp in &s.model.spaces {
        out.push(Entry { title: s.model.space_name(sp, &home), kind: "Space", about: "", pick: Pick::Space(sp.id.clone()) });
    }
    if let Some(sp) = s.model.active_space() {
        for (t, title) in sp.tabs.iter().zip(rundr_shell::view_data::tab_titles(&s.model, sp, &s.known.live)) {
            out.push(Entry { title, kind: "Tab", about: "", pick: Pick::Tab(t.id.clone()) });
        }
    }
    let kids = s.kids();
    for a in agents::arrange(&s.tracker, &s.agent_rows(), &kids).list {
        let about = rundr_ui::agent_mark::status_words(&a.status).unwrap_or_default();
        out.push(Entry { title: format!("{} \u{b7} {}", super::sidebar::label_of(s, &a), a.space_name), kind: "Agent", about, pick: Pick::Agent(a.address) });
    }
    out
}

/// How many commands a stress scene adds to the palette (`scenes::perf`): none in a window.
fn extra_commands() -> usize {
    #[cfg(feature = "dev")]
    return crate::scenes::perf::palette_extra();
    #[cfg(not(feature = "dev"))]
    0
}

/// The whole list: the commands (the table's, which a process makes once), what the window has now (`live`), the stress scene's commands, and every row of the Settings page,
/// "Settings: <row>" (it opens the page at the row, scrolled to it and lit).
fn assemble(live: Vec<Entry>, extra: usize) -> List {
    let mut out: Vec<Entry> = crate::commands::palette_entries()
        .into_iter()
        // The automations run by hand are listed by what is in front now (`live`), not as a table of the build.
        .filter(|(_, action)| !action.starts_with("automation.run:"))
        .map(|(title, action)| {
            let about = rundr_ui::palette_about::about(&action);
            Entry { title, kind: "Command", about, pick: Pick::Action(action) }
        })
        .collect();
    let from = out.len();
    out.extend(live);
    let live = from..out.len();
    out.extend((0..extra).map(|i| Entry { title: format!("Go to space {i}: project {}", i * 7 % 1013), kind: "Command", about: "", pick: Pick::Action("space.next".to_owned()) }));
    out.extend(rundr_feature_settings::reveal::palette_entries::<crate::state::Rundr>().into_iter().map(|(title, action)| Entry { title, kind: "Setting", about: "", pick: Pick::Action(action) }));
    List::new(out, live, extra)
}

thread_local! {
    static KEPT: std::cell::RefCell<Option<std::rc::Rc<List>>> = const { std::cell::RefCell::new(None) };
}

/// Everything the palette can run now, the one list kept between frames. What a window changes is small (its spaces, the shown space's tabs, its agents); the commands and the
/// Settings rows are a table of the build (a platform's rows are fixed for the process), and the stress scene's commands are one number. So a frame makes the entries of the first, and the
/// list is made again only when they, or that number, differ from the ones it was made from: every field `live` reads (a name, an id, the order of the agents, a program's name) is in
/// an entry it makes, and the comparison is of whole entries. A frame in which none changed gets the same `Rc` back.
pub fn entries(s: &Rundr) -> std::rc::Rc<List> {
    let (live, extra) = (live(s), extra_commands());
    KEPT.with_borrow_mut(|kept| {
        if let Some(list) = kept.as_ref().filter(|l| l.made_from(&live, extra)) {
            return list.clone();
        }
        let list = std::rc::Rc::new(assemble(live, extra));
        *kept = Some(list.clone());
        list
    })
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
        if self.autos.ask.is_some() {
            return rundr_feature_automations_ui::ask::key(self, ev, tx);
        }
        if self.over.palette.edit.is_composing() {
            return false;
        }
        let rows = rows_for(entries(self), &self.over.palette.edit.text, &self.ui.recent, place_of(self));
        let shown = &rows.shown;
        let active = self.over.palette.active.min(shown.len().saturating_sub(1));
        let lit = shown.get(active).map(|r| &rows.all[r.entry]);
        let lit_action = lit.and_then(command_of).map(str::to_owned);
        if rebind::rebind_key(self, ev, lit_action.as_deref(), tx) {
            return true;
        }
        if ev.key == Key::Escape {
            self.cancel_overlay(Kind::Palette);
            return true;
        }
        if ev.mods.alt || ev.mods.logo {
            return false;
        }
        if ev.key == Key::Enter {
            if !tx.key_repeat() && let Some(r) = shown.get(active) {
                let pick = rows.all[r.entry].pick.clone();
                self.choose_palette(pick, tx);
            }
            return true;
        }
        let control = ev.mods.ctrl && !ev.mods.shift;
        let empty = self.over.palette.edit.text.is_empty();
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
        self.over.palette.active = to;
        tx.scroll_into_view(row_key(to));
        true
    }
}

fn row_key(n: usize) -> String {
    format!("palette-row-{n}")
}

/// One row: the command's name, what it does after it (muted, on the lit row only, so the list stays as quiet as OpenCode's), its keys as caps at the end (Ctrl+Enter, in the foot, sets the lit
/// command's shortcut); while its key is being recorded the keys give way to what is typed and how to stop.
fn entry(s: &Rundr, p: &Pal, e: &Entry, n: usize, lit: bool) -> El {
    let action = command_of(e);
    let recording = action.and_then(|a| s.page.shortcuts.rebind.recording().filter(|(id, _, _)| *id == a));
    let tone = if lit { KeyTone::Selected } else { KeyTone::Row };
    let mut opt = Opt::new(row_key(n), e.title.clone()).role("option").active(lit);
    if lit && !e.about.is_empty() && recording.is_none() {
        // At most 280 wide, so the name is never what is squeezed: the description gives way to it.
        opt = opt.after(text(e.about).key("about").font(UI).color(rundr_ui::tokens::colors(p.dark).muted_on(rundr_ui::tokens::Surface::Lit, rundr_ui::tokens::Ground::Layer1)).shrink().min_w(0.0).max_w(280.0).truncate());
    }
    if let Some((_, _, strokes)) = recording {
        opt = opt.trailing(row().key("recording").gap(8.0).center_y().shrink().min_w(0.0).child(text(record_words(strokes)).font(UI).color(p.text).shrink().min_w(0.0).truncate()).child(key_hint(p, "Esc", KeySize::Md, tone)).child(text("to cancel").font(UI).color(p.muted).single_line()));
    } else if let Some(caps) = action.and_then(|a| s.keys.map.caps_for(a)) {
        opt = opt.trailing(key_caps(p, &caps, KeySize::Md, tone).key("keys"));
    }
    let pick = e.pick.clone();
    popover::option_tx::<Rundr>(p, LIST, opt, move |s: &mut Rundr, _tx: &mut Tx| s.over.palette.active = n, move |s: &mut Rundr, tx: &mut Tx| s.choose_palette(pick.clone(), tx))
        .fill(if lit { p.row_active } else { Color::TRANSPARENT })
}

pub fn build(s: &Rundr, k: &Kit, layer: &mut Vec<El>) {
    // A question a script of an automation asks takes the palette's place until it is answered (`rundr_feature_automations_ui::ask`).
    if s.autos.ask.is_some() {
        return rundr_feature_automations_ui::ask::build(s, k.dark, layer);
    }
    let p: &'static Pal = rundr_ui::theme::pal(k.dark);
    let rows = rows_for(entries(s), &s.over.palette.edit.text, &s.ui.recent, place_of(s));
    let field = popover::search_field(p, "palette-input", &s.over.palette.edit, "Search commands, spaces and agents\u{2026}")
        .label("Command palette")
        .on_edit(|s: &mut Rundr| &mut s.over.palette.edit)
        .on_input_change(|s: &mut Rundr, _tx: &mut Tx| s.over.palette.active = 0)
        .on_input_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.palette_key(ev, tx));
    // Only the rows in and near the view are built and laid out (`virtual_rows`): a list of thousands costs what a screenful does.
    let list = if rows.shown.is_empty() {
        rune::col().key("palette-rows").w_full().padding(LIST.inset).child(row().key("palette-none").h(LIST.row_h).px(LIST.pad_l).center_y().child(text("Nothing matches.").font(UI).color(rundr_ui::tokens::colors(p.dark).dim(rundr_ui::tokens::On::LAYER1)).key("empty-text")))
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
                    Line::Row(n) => entry(s, p, &build.all[build.shown[n].entry], n, n == s.over.palette.active.min(build.shown.len().saturating_sub(1))),
                },
            )
            .virtual_rows_version(rows.version)
    };
    let list_h = rows.height;
    // In a narrow window the palette is a sheet from the bottom edge (`opencode_ui::sheet`, as the dialogs are): the list is as tall as the sheet leaves
    // (three quarters of the window, less its handle, its foot and the search row).
    let room = room_of(s) - rebind::FOOT;
    let lit = rows.shown.get(s.over.palette.active.min(rows.shown.len().saturating_sub(1))).map(|r| &rows.all[r.entry]);
    let content = rune::col()
        .key("palette-content")
        .w_full()
        .shrink()
        .min_h(0.0)
        .child(popover::search_row(p, "palette-search", field, Vec::new()))
        .child(list_in(p, list, list_h, room))
        .child(popover::divider(p, "palette-foot-rule"))
        .child(rebind::foot(s, p, lit.and_then(command_of).map_or(rebind::Lit::Other, rebind::Lit::Command)));
    shell(s, p, content, "Command palette", (|s: &mut Rundr| s.cancel_overlay(Kind::Palette), |s: &mut Rundr, _tx: &mut Tx| s.cancel_overlay(Kind::Palette)), layer);
}

/// The list as the palette's one scroller: at most `room` tall, and as tall as its rows.
pub(super) fn list_in(p: &'static Pal, list: El, list_h: f32, room: f32) -> El {
    rundr_ui::scrolls::bar(
        p,
        opencode_ui::scroller::scroller("palette-list").hidden(rune::col().w_full().h(list_h.min(room.clamp(LIST.row_h, LIST_MAX))).shrink().min_h(0.0).scroll_fade(rune::ScrollFade::strength(8.0)), list),
    )
}

/// How tall the list may be: what the window leaves under the search row.
pub(super) fn room_of(s: &Rundr) -> f32 {
    let win = crate::views::dialogs::window(s);
    let (_, max_h) = place(win);
    if crate::narrow::is(s) { (win[1] * 0.75).min(win[1] - 16.0) - 40.0 - SEARCH_ROW } else { max_h - SEARCH_ROW }
}

/// What a press outside does: in the card, and in the narrow window's sheet.
pub(super) type Dismiss = (fn(&mut Rundr), fn(&mut Rundr, &mut Tx));

/// The palette's frame around `content`: a sheet from the bottom edge in a narrow window, else the card under the top edge. `dismiss`: a press outside.
pub(super) fn shell(s: &Rundr, p: &'static Pal, content: El, label: &'static str, dismiss: Dismiss, layer: &mut Vec<El>) {
    let win = crate::views::dialogs::window(s);
    let (top, max_h) = place(win);
    if crate::narrow::is(s) {
        layer.extend(opencode_ui::sheet::sheet::<Rundr>(p, "palette-sheet", false, 0.0, win[1], content, dismiss.1));
        return;
    }
    let surface = popover::surface::<Rundr>(p, LIST, "palette", label)
        .role("dialog")
        .w((win[0] - 2.0 * rundr_ui::quick_open::EDGE).clamp(0.0, WIDTH))
        .max_h(max_h)
        .shrink()
        .clip_rounded(LIST.radius())
        .modal(true, dismiss.0)
        .child(content);
    layer.extend(opencode_ui::widgets::modal("palette", p, surface, Some(top)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_ui::palette_list::visible;

    // ---- the entries kept between frames, and the ranking narrowed ----------------------------------------------------------------------

    fn no_state() -> Rundr {
        unreachable!("the state under test is given")
    }

    /// A scene's state: the window as the scene leaves it, in a settings folder of its own.
    fn scene(name: &str) -> (Rundr, rundr_testkit::tmp::Tmp) {
        let home = rundr_testkit::tmp::Tmp::new(&format!("palette-{name}"));
        rundr_settings::set_test_home(home.to_path_buf());
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
        let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
        let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no scene {name:?}"));
        build(&mut s);
        (s, home)
    }

    // A narrowed ranking that left out a match or ordered ties another way would list the wrong row first, with nothing to say so.
    #[test]
    fn a_query_ranked_from_the_last_ones_matches_is_the_full_ranking() {
        let (s, _home) = scene("perf-palette");
        let list = assemble(live(&s), extra_commands());
        assert!(list.len() > 2_000, "the fixture is the stress scene's: {} entries", list.len());
        fn chars(q: &str) -> Vec<&str> {
            q.char_indices().map(|(i, c)| &q[..i + c.len_utf8()]).collect()
        }
        for query in ["go to space 9", "sp", "set th", "go to space 9: project 63", "  Go to  SPACE 1 ", "zqxj", "go\u{a0}to sp\u{e4}ce"] {
            // Typing it letter by letter, then deleting it letter by letter: each answer is the full ranking of that start.
            let prefixes = chars(query);
            for (n, prefix) in prefixes.iter().chain(prefixes.iter().rev()).enumerate() {
                if prefix.trim().is_empty() {
                    assert_eq!(list.filter(prefix), (0..list.len()).collect::<Vec<_>>(), "an empty query is every entry");
                } else {
                    assert_eq!(list.filter(prefix), list.rank_all(prefix), "{query:?}: {prefix:?} (step {n})");
                }
            }
            // The same again, from a list that has not seen the query: the first word's start ranks everything, the rest narrow it.
            let fresh = assemble(live(&s), extra_commands());
            for prefix in &prefixes {
                if !prefix.trim().is_empty() {
                    assert_eq!(fresh.filter(prefix), fresh.rank_all(prefix), "{query:?}: {prefix:?}, typed once");
                }
            }
        }
        // Changed in the middle, cleared, and typed again: the memory of the other query is not used.
        let list = assemble(live(&s), extra_commands());
        for query in ["go to space 9", "go to spce 9", "go to", "", "sp", "spa", "s", "sp", "xyz", "go", "go to space 99", "go to space 9"] {
            let found = list.filter(query);
            if query.is_empty() {
                assert_eq!(found.len(), list.len());
            } else {
                assert_eq!(found, list.rank_all(query), "{query:?}");
            }
        }
        let wide = list.filter("go");
        let narrow = list.filter("go to space 9");
        assert!(!narrow.is_empty() && narrow.len() < wide.len() && wide.len() > 2_000, "the chain narrows: {} then {}", wide.len(), narrow.len());
        assert!(list.filter("zqxj").is_empty(), "a query that matches nothing");
    }

    fn titles(list: &List) -> Vec<(String, Pick)> {
        list.iter().map(|e| (e.title.clone(), e.pick.clone())).collect()
    }

    // A list that went on showing a renamed space or a closed tab would run the wrong command; one made again at every frame would be the cost this removed.
    #[test]
    fn the_list_is_made_again_when_a_space_tab_or_agent_changed_and_not_otherwise() {
        type Change = fn(&mut Rundr);
        let table: [(&str, Change, bool); 10] = [
            ("nothing changed", |_| {}, false),
            ("the row the keys are on", |s| s.over.palette.active = 1, false),
            ("the recent commands", |s| s.ui.recent = vec!["tab.new".into()], false),
            ("a space renamed", |s| s.model.spaces[0].rename("renamed"), true),
            ("a tab added", |s| assert!(s.model.add_tab("sp1", rundr_core::model::Tab::new("tab9", "extra", "p9", "t9"))), true),
            ("a tab closed", |s| assert!(!s.model.remove_tab("tab9").0.is_empty()), true),
            ("an agent appears", |s| assert!(s.model.set_word("t1", Some("working".into()), Some("claude-code".into()), true)), true),
            ("an agent's tab renamed", |s| s.model.spaces[0].tabs[0].rename("Renamed task"), true),
            ("an agent goes", |s| assert!(s.model.set_word("t2", None, None, true)), true),
            ("a second space", |s| s.model.add_space("sp2", "other", "/work/other", rundr_core::model::Tab::new("tab5", "main", "p5", "t5")), true),
        ];
        let (mut s, _home) = scene("palette");
        for (what, change, rebuilt) in table {
            let before = entries(&s);
            change(&mut s);
            let after = entries(&s);
            assert_eq!(!std::rc::Rc::ptr_eq(&before, &after), rebuilt, "{what}: whether the list was made again");
            let fresh = assemble(live(&s), extra_commands());
            assert_eq!(titles(&after), titles(&fresh), "{what}: the list is what a fresh one is");
            assert!(std::rc::Rc::ptr_eq(&after, &entries(&s)), "{what}: a second frame has the same list");
            // The rows drawn are of that list, and a row's entry is the one listed in it: what is run is what was shown.
            let rows = rows_for(after.clone(), "go to", &s.ui.recent, "");
            assert!(std::rc::Rc::ptr_eq(&rows.all, &after), "{what}: the rows are of the list");
            let drawn: Vec<(String, Pick)> = rows.shown.iter().map(|r| (rows.all[r.entry].title.clone(), rows.all[r.entry].pick.clone())).collect();
            let expected: Vec<(String, Pick)> = visible(&fresh, "go to", &s.ui.recent, "").iter().map(|r| (fresh[r.entry].title.clone(), fresh[r.entry].pick.clone())).collect();
            assert_eq!(drawn, expected, "{what}: the rows");
        }
    }

}
