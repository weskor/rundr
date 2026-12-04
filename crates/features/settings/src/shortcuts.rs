//! Settings › Shortcuts: every command with the keys it has now (the window's, a terminal's and the Changes view's, its sequences included), a search, and the
//! recording of a new key. Press a key of a row to record its replacement (Escape stops, Backspace takes the key off), `+` adds another key to the row, a key
//! that starts a sequence of the Changes view (`space`, `g`, `]`) goes on recording until the sequence is complete (Enter takes what is typed as it is).
//! Another command's key is refused naming it, and the person may give it over; a key the Changes view's grammar would make mean two things in two modes is
//! refused with the reason. What is chosen is written to `keys.json` (`keyedit`) and put to work at once. Layout after OpenCode's Shortcuts page
//! (`features/settings/src/pages/shortcuts.rs`: the Idle, Saved and Recording states and the Stroke, Backspace and Escape events).

use super::recorder::{self, At, Edit, Effect, Event, Line, Notice, State as Recorder};
use rundr_settings::rows::{ROW_MIN};
use crate::keyedit::{Editor, Group, MAX_STROKES, Press, Refusal, Row, Stroke, stroke_of};
use crate::*;
use rundr_ui::widgets::keycaps;
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Keybind, Kit, TextInput};
use rune_theme_opencode::icons as ic;

pub struct State {
    pub filter: TextEdit,
    /// What the page is doing about a key and what it says about the last change: one machine ([`recorder`]).
    pub recorder: Recorder,
    /// The person's keys file as the editor holds it; read when the page opens and again when the file changes on disk ([`shortcuts_reload`]): a view reads nothing.
    pub editor: Option<Editor>,
    /// Why the keys file does not read, while it does not: the page says so and changes nothing.
    pub problem: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        State { filter: TextEdit::new(""), recorder: Recorder::Idle, editor: None, problem: None }
    }
}

impl State {
    pub fn recording(&self) -> Option<&str> {
        self.recorder.recording().map(|(id, _, _)| id)
    }

    /// The page was opened or closed, or went to another section: no recording survives it.
    pub fn leave(&mut self) {
        recorder::step(&mut self.recorder, Event::Leave);
    }
}

/// Reads the keys file into the editor (the page opened, or the file changed on disk): one small read of the person's own file, here and never in a view.
pub fn shortcuts_reload<H: PageView>(s: &mut H) {
    let text = std::fs::read_to_string(rundr_settings::file("keys.json")).unwrap_or_default();
    let shortcuts = &mut s.page_mut().shortcuts;
    match Editor::new(&text) {
        Ok(editor) => (shortcuts.editor, shortcuts.problem) = (Some(editor), None),
        Err(why) => (shortcuts.editor, shortcuts.problem) = (None, Some(why)),
    }
}

/// The editor over the keys file: the one [`shortcuts_reload`] made, or why the file does not read.
pub fn keys_editor<H: PageView>(s: &mut H) -> Result<&mut Editor, String> {
    if s.page().shortcuts.editor.is_none() && s.page().shortcuts.problem.is_none() {
        shortcuts_reload(s);
    }
    match s.page().shortcuts.problem.clone() {
        Some(why) => Err(why),
        None => Ok(s.page_mut().shortcuts.editor.as_mut().expect("loaded")),
    }
}

/// The editor's rows, or why there are none.
pub fn shortcut_rows<H: PageView>(s: &mut H) -> Result<Vec<Row>, String> {
    Ok(keys_editor(s)?.rows())
}

/// Writes the editor's file and makes its keys the window's. False, with the window's keys as they were, where the file could not be written.
pub fn keys_apply<H: PageView>(s: &mut H) -> bool {
    let Some(editor) = s.page().shortcuts.editor.clone() else { return true };
    let path = rundr_settings::file("keys.json");
    let text = editor.text();
    if editor.is_default() && !path.exists() {
        // Nothing to keep: no file is made for a person who changed nothing (or changed it all back).
    } else if !rundr_settings::write_atomic(&path, &text) {
        return false;
    }
    let (keymap, problems) = editor.keymap();
    s.set_keys(keymap, problems, rundr_settings::mtime(&path));
    true
}

/// The recorder takes `event`; what it asks for is done here, and what that came to goes back to it.
pub fn shortcut_event<H: PageView>(s: &mut H, event: Event, tx: &mut Tx) {
    for effect in recorder::step(&mut s.page_mut().shortcuts.recorder, event) {
        match effect {
            Effect::Blur => {
                tx.blur();
                s.page_mut().shortcuts.filter.focused = false;
            }
            Effect::Edit(edit) => {
                let came_to = shortcut_edit(s, edit);
                shortcut_event(s, came_to, tx);
            }
        }
    }
}

/// Makes one edit of the keys file, writes it and puts it to work: what it came to. A file that cannot be written leaves the editor as it was, so the page
/// never shows a key the window does not have.
pub fn shortcut_edit<H: PageView>(s: &mut H, edit: Edit) -> Event {
    let at = match &edit {
        Edit::Set { id, .. } | Edit::Remove { id, .. } | Edit::ResetOne { id } => At::Row(id.clone()),
        Edit::ResetAll => At::Page,
    };
    if edit == Edit::ResetAll {
        return shortcuts_reset_all(s);
    }
    let before = match keys_editor(s) {
        Ok(editor) => editor.clone(),
        Err(why) => return Event::Declined { at, why },
    };
    let editor = s.page_mut().shortcuts.editor.as_mut().expect("read just now");
    let said = match edit {
        Edit::Set { id, replacing, strokes, reassign } => match editor.set(&id, replacing.as_deref(), &strokes, reassign) {
            Ok(said) => said,
            Err(Refusal::Clash { title, key, .. }) => return Event::Clashed { title, key },
            Err(Refusal::Said(why)) => return Event::Declined { at, why },
        },
        Edit::Remove { id, words } => {
            editor.remove(&id, &words);
            format!("{} has one key fewer", crate::keyedit::title_of(&id))
        }
        Edit::ResetOne { id } => editor.reset_one(&id),
        Edit::ResetAll => unreachable!("handled above"),
    };
    if !keys_apply(s) {
        s.page_mut().shortcuts.editor = Some(before);
        return Event::Declined { at, why: "keys.json could not be written".into() };
    }
    Event::Applied { at, said }
}

/// Every key as shipped. The file it replaces is kept beside it (`keys.old-<time>.json`), and where that cannot be done nothing changes.
pub fn shortcuts_reset_all<H: PageView>(s: &mut H) -> Event {
    let path = rundr_settings::file("keys.json");
    if path.exists()
        && !s.headless()
        && let Err(e) = std::fs::rename(&path, path.with_extension(format!("old-{}", rundr_core::model::now_ms())))
    {
        return Event::Declined { at: At::Page, why: format!("keys.json could not be set aside ({e})") };
    }
    let mut editor = s.page_mut().shortcuts.editor.take().unwrap_or_else(|| Editor::new("").expect("an empty file reads"));
    editor.reset_all();
    s.page_mut().shortcuts.editor = Some(editor);
    s.set_keys(rundr_settings::keys::catalog().defaults(), Vec::new(), rundr_settings::mtime(&path));
    Event::Applied { at: At::Page, said: "Every shortcut is back to its shipped keys".into() }
}


/// Whether the strokes typed so far start a longer sequence of the Changes view: recording goes on for the next key.
fn is_leader(strokes: &[Stroke]) -> bool {
    let Some(tokens) = strokes.iter().map(|s| s.token.clone()).collect::<Option<Vec<String>>>() else { return false };
    rundr_settings::seq::table().iter().any(|(seq, _)| seq.len() > tokens.len() && seq[..tokens.len()] == tokens[..])
}

/// A key while the page is recording: true when it was taken.
pub fn key<H: PageView>(s: &mut H, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some((id, _, strokes)) = s.page().shortcuts.recorder.recording() else { return false };
    let (id, mut typed) = (id.to_owned(), strokes.to_vec());
    tx.instant();
    let bare = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.shift || ev.mods.logo);
    match &ev.key {
        Key::Escape => shortcut_event(s, Event::Escape, tx),
        Key::Backspace | Key::Delete if bare => shortcut_event(s, Event::Erase, tx),
        Key::Enter if bare && !typed.is_empty() => shortcut_event(s, Event::Commit, tx),
        Key::Modifier { .. } => {}
        _ => {
            let Some(stroke) = stroke_of(ev, tx) else { return true };
            typed.push(stroke.clone());
            let changes = shortcut_rows(s).ok().and_then(|rows| rows.into_iter().find(|r| r.id == id)).is_some_and(|r| r.group == Group::Changes);
            let leader = changes && typed.len() < MAX_STROKES && is_leader(&typed);
            shortcut_event(s, Event::Stroke { stroke, leader }, tx);
        }
    }
    true
}

// ---- the page ----------------------------------------------------------------------------------------------------------------------------

/// Whether `row` is a hit for the words of `query` (every word is in its title, its keys or its id).
fn hit(row: &Row, query: &str) -> bool {
    let hay = format!("{} {} {}", row.title, row.keys.iter().map(|k| k.label.as_str()).collect::<Vec<_>>().join(" "), row.id).to_lowercase();
    query.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

/// What a key's chip says.
fn chip_words<H: PageView>(s: &H, id: &str, key: &Press) -> (String, bool) {
    match s.page().shortcuts.recorder.recording() {
        Some((now, Some(replacing), strokes)) if now == id && replacing == key.words => (record_words(strokes), true),
        _ => (key.label.clone(), false),
    }
}

fn record_words(strokes: &[Stroke]) -> String {
    if strokes.is_empty() { "Press keys\u{2026}".to_owned() } else { format!("{} \u{2026}", strokes.iter().map(|s| s.token.clone().unwrap_or_else(|| s.chord.label())).collect::<Vec<_>>().join(" ")) }
}

fn chip<H: PageView>(k: &Kit, key: String, label: String, words: String, on: bool, muted: bool, press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    let c = &k.c;
    let mut caps = row().gap(4.0).center_y();
    if on || muted {
        caps = caps.child(text(words).font(k.ty.ui_medium).color(if on { c.text_base } else { c.text_muted }));
    } else {
        caps = caps.child(Keybind::new(&keycaps(&words)).build(k));
    }
    let e = row()
        .key(key)
        .role("button")
        .label(label)
        .expanded(on)
        .min_h(26.0)
        .px(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(if on { c.pressed } else { rune::Color::TRANSPARENT })
        .hover(if on { c.pressed } else { c.hover })
        .on_press_tx(press)
        .child(caps);
    rundr_ui::buttons::leaves_keys(e)
}

fn small_icon<H: PageView>(k: &Kit, key: String, glyph: &'static rune::Icon, label: &str, press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    let b = IconButton::new(glyph).control_size(ControlSize::Small).variant(IconButtonVariant::GhostMuted).label(label.to_owned()).on_press_tx(press).build(k).key(key);
    rundr_ui::widgets::tip(rundr_ui::buttons::leaves_keys(b), label)
}

/// One command's row: its title, its keys as chips, `+` and the reset, and under it what the last change said.
fn command_row<H: PageView>(s: &H, k: &Kit, r: &Row) -> El {
    let c = &k.c;
    let id = r.id.clone();
    let mut chips = row().gap(2.0).center_y().justify_end().flex_wrap().max_w(360.0);
    if r.keys.is_empty() {
        let (words, on) = match s.page().shortcuts.recorder.recording() {
            Some((now, None, strokes)) if now == id => (record_words(strokes), true),
            _ => ("Unassigned".to_owned(), false),
        };
        let rid = id.clone();
        chips = chips.child(chip(k, format!("shortcut-{id}-new"), format!("{}: {words}", r.title), words, on, true, move |s: &mut H, tx| shortcut_event(s, Event::Press { id: rid.clone(), replacing: None }, tx)));
    }
    for (n, key) in r.keys.iter().enumerate() {
        let (words, on) = chip_words(s, &id, key);
        let (rid, kw) = (id.clone(), key.words.clone());
        chips = chips.child(chip(k, format!("shortcut-{id}-{n}"), format!("{}: {words}", r.title), words, on, on, move |s: &mut H, tx| shortcut_event(s, Event::Press { id: rid.clone(), replacing: Some(kw.clone()) }, tx)));
        if on {
            let (rid, kw) = (id.clone(), key.words.clone());
            chips = chips.child(small_icon(k, format!("shortcut-{id}-{n}-unbind"), &ic::OUTLINE_TRASH, "Take this key off", move |s: &mut H, tx| shortcut_event(s, Event::Unbind { id: rid.clone(), words: kw.clone() }, tx)));
        }
    }
    if !r.keys.is_empty() {
        let rid = id.clone();
        let adding = s.page().shortcuts.recorder.recording().filter(|(now, replacing, _)| *now == id && replacing.is_none());
        if let Some((_, _, strokes)) = adding {
            chips = chips.child(text(record_words(strokes)).font(k.ty.ui_medium).color(c.text_base).key(format!("shortcut-{id}-adding")));
        } else {
            chips = chips.child(small_icon(k, format!("shortcut-{id}-add"), &ic::PLUS, "Add another key", move |s: &mut H, tx| shortcut_event(s, Event::Press { id: rid.clone(), replacing: None }, tx)));
        }
    }
    if r.changed {
        let rid = id.clone();
        chips = chips.child(small_icon(k, format!("shortcut-{id}-reset"), &ic::RESET, "Reset to the shipped keys", move |s: &mut H, tx| shortcut_event(s, Event::Reset { id: rid.clone() }, tx)));
    }
    let head = row()
        .key(format!("shortcut-{id}"))
        .w_full()
        .min_h(ROW_MIN)
        .px(16.0)
        .py(8.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        // The row that is taking a key is lit, so what the next key will change is plain.
        .fill(if s.page().shortcuts.recorder.recording().is_some_and(|(now, _, _)| now == id) { c.layer_02 } else { rune::Color::TRANSPARENT })
        .child(text(r.title.clone()).font(k.ty.ui).color(c.text_base).grow(1.0).shrink().min_w(0.0).truncate_fade().help_when_truncated(r.title.clone()).key(format!("shortcut-{id}-title")))
        .child(chips);
    match s.page().shortcuts.recorder.line_of(&id) {
        Some(notice) => col().key(format!("shortcut-{id}-block")).w_full().child(head).child(notice_row::<H>(k, notice)),
        None => col().key(format!("shortcut-{id}-block")).w_full().child(head),
    }
}

/// A line of words under the page's bar: muted where it reports a change, in the danger ink where it says why one was not made.
fn line_row(k: &Kit, key: &'static str, line: &Line) -> El {
    let (words, ink) = match line {
        Line::Done(words) => (words, k.c.text_muted),
        Line::Failed(words) => (words, k.c.danger.fg),
    };
    row().key(key).w_full().px(16.0).pb(10.0).gap(10.0).center_y().child(text(words.clone()).font(k.ty.small).color(ink).wrap().grow(1.0).shrink().min_w(0.0).key(format!("{key}-text")))
}

/// What the last change said, under its row.
fn notice_row<H: PageView>(k: &Kit, notice: Notice<'_>) -> El {
    let c = &k.c;
    let (words, ink) = match notice {
        Notice::Said(Line::Done(words)) => (words.clone(), c.text_muted),
        Notice::Said(Line::Failed(words)) => (words.clone(), c.danger.fg),
        Notice::Why(words) => (words.to_owned(), c.danger.fg),
        Notice::Clash { title, key } => (format!("{key} is already {title}. Give it to this command instead?"), c.danger.fg),
    };
    let mut line = row().key("shortcut-notice").w_full().px(16.0).pb(10.0).gap(10.0).center_y().child(text(words).font(k.ty.small).color(ink).wrap().grow(1.0).shrink().min_w(0.0).key("shortcut-notice-text"));
    if matches!(notice, Notice::Clash { .. }) {
        line = line
            .child(Button::new("Cancel").variant(ButtonVariant::Ghost).control_size(ControlSize::Small).on_press_tx(|s: &mut H, tx: &mut Tx| shortcut_event(s, Event::Dismiss, tx)).build(k).key("shortcut-clash-cancel"))
            .child(Button::new("Reassign").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press_tx(|s: &mut H, tx: &mut Tx| shortcut_event(s, Event::Reassign, tx)).build(k).key("shortcut-clash-reassign"));
    }
    line
}

/// The page's own body: the search, then each group's card. A file that does not read says so instead.
pub fn build<H: PageView>(s: &H, k: &Kit, query: &str) -> Vec<El> {
    let c = &k.c;
    let loaded = match (&s.page().shortcuts.editor, &s.page().shortcuts.problem) {
        (Some(e), _) => Ok(e.clone().rows()),
        (None, Some(why)) => Err(why.clone()),
        (None, None) => Ok(Editor::new("").map(|e| e.rows()).unwrap_or_default()),
    };
    let all = match loaded {
        Ok(all) => all,
        Err(why) => return vec![rundr_settings::rows::card(k, "shortcuts-problem", vec![rundr_settings::rows::note("shortcuts-problem-row", text(format!("{why}. Fix the file by hand first; shortcuts are not changed from here while it does not read.")).font(k.ty.small).color(c.danger.fg).wrap())])],
    };
    let query = query.trim();
    let mut out = Vec::new();
    let mut any = false;
    for group in Group::ALL {
        let rows: Vec<&Row> = all.iter().filter(|r| r.group == group && (query.is_empty() || hit(r, query))).collect();
        if rows.is_empty() {
            continue;
        }
        any = true;
        out.push(rundr_settings::rows::heading(k, format!("shortcuts-group-{}", group.title()), group.title()));
        let mut card = col().key(format!("shortcuts-{}", group.title())).w_full().radius(rundr_ui::tokens::radius::CARD_INNER).fill(c.layer_01).clip_rounded(rundr_ui::tokens::radius::CARD_INNER).box_shadow(rundr_ui::tokens::elevation::ring_in(c.border_muted));
        for (i, r) in rows.into_iter().enumerate() {
            if i > 0 {
                card = card.child(col().w_full().px(16.0).child(rundr_ui::tokens::border::rule_h(c.border_base)));
            }
            card = card.child(command_row(s, k, r));
        }
        out.push(card);
    }
    if !any {
        out.push(col().key("shortcuts-none").w_full().py(16.0).child(text(format!("No shortcut matches \u{201c}{query}\u{201d}")).font(k.ty.ui).color(c.text_muted)));
    }
    out
}

/// The search field and "Reset all", above the cards.
pub fn head<H: PageView>(s: &H, k: &Kit) -> El {
    let changed = s.page().shortcuts.editor.as_ref().is_some_and(|e| !e.is_default());
    let search = TextInput::new(&s.page().shortcuts.filter)
        .placeholder("Search shortcuts")
        .label("Search shortcuts")
        .leading_icon(&ic::MAGNIFYING_GLASS)
        .on_edit(|s: &mut H| &mut s.page_mut().shortcuts.filter)
        .on_key(|_: &mut H, _: &KeyEvent, _: &mut Tx| false)
        .build(k)
        .key("shortcuts-search");
    let reset = Button::new("Reset all")
        .variant(ButtonVariant::Neutral)
        .disabled(!changed)
        .on_press_tx(|s: &mut H, tx: &mut Tx| shortcut_event(s, Event::ResetAll, tx))
        .build(k)
        .key("shortcuts-reset-all");
    let bar = row().key("shortcuts-head").w_full().gap(12.0).center_y().child(search.grow(1.0).min_w(0.0)).child(reset);
    // What the whole page was told ("Every shortcut is back to its shipped keys", or why that could not be done) is under the bar: no row is about it.
    match s.page().shortcuts.recorder.page_line() {
        Some(line) => col().key("shortcuts-head-block").w_full().child(bar).child(line_row(k, "shortcuts-page-notice", line)),
        None => bar,
    }
}
