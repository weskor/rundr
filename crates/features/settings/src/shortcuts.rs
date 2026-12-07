//! Settings › Shortcuts: every command with the keys it has now (the window's, a terminal's and the Changes view's, its sequences included), a search, and the
//! recording of a new key. Press a key of a row to record its replacement (Escape stops, Backspace takes the key off), `+` adds another key to the row, a key
//! that starts a sequence of the Changes view (`space`, `g`, `]`) goes on recording until the sequence is complete (Enter takes what is typed as it is).
//! Another command's key is refused naming it, and the person may give it over; a key the Changes view's grammar would make mean two things in two modes is
//! refused with the reason. What is chosen is written to `keys.json` (`keyedit`) and put to work at once. Layout after OpenCode's Shortcuts page
//! (`features/settings/src/pages/shortcuts.rs`: the Idle, Saved and Recording states and the Stroke, Backspace and Escape events).

use rundr_settings::recorder::{self, At, Edit, Effect, Event, Line, Notice, State as Recorder, record_words};
use rundr_settings::rows::{ROW_MIN};
use rundr_settings::keyedit::{Area, Editor, Press, Row};
use rundr_settings::keysave::{self, Keyed};
use crate::*;
use opencode_ui::focus::FocusExt as _;
use rune::{El, KeyEvent, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, TextInput};
use rune_theme_opencode::icons as ic;

pub struct State {
    pub filter: TextEdit,
    /// What the page is doing about a key and what it says about the last change: one machine ([`recorder`]).
    pub recorder: Recorder,
    /// The command palette's row recording a shortcut (`rebind`): the same machine, one more of it.
    pub rebind: Recorder,
    /// The person's keys file as the editor holds it; read when the page opens and again when the file changes on disk ([`shortcuts_reload`]): a view reads nothing.
    pub editor: Option<Editor>,
    /// Why the keys file does not read, while it does not: the page says so and changes nothing.
    pub problem: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        State { filter: TextEdit::new(""), recorder: Recorder::Idle, rebind: Recorder::Idle, editor: None, problem: None }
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


/// The recorder takes `event`; what it asks for is done here, and what that came to goes back to it. `held` finds the recorder and the text field that must let go of the
/// keyboard (the page's own: both rows are recorded by this one function, and edit one keys file through [`shortcut_edit`]); the command palette's search field is what
/// takes the keys there, so it answers `None` and keeps them.
pub fn recorder_event<H: PageView>(s: &mut H, event: Event, tx: &mut Tx, held: fn(&mut H) -> (&mut Recorder, Option<&mut TextEdit>)) {
    for effect in recorder::step(held(s).0, event) {
        match effect {
            Effect::Blur => {
                if let Some(field) = held(s).1 {
                    tx.blur();
                    field.focused = false;
                }
            }
            Effect::Edit(edit) => {
                let came_to = shortcut_edit(s, edit);
                recorder_event(s, came_to, tx, held);
            }
        }
    }
}

/// [`recorder_event`] for the Settings page's own row.
pub fn shortcut_event<H: PageView>(s: &mut H, event: Event, tx: &mut Tx) {
    recorder_event(s, event, tx, |s: &mut H| {
        let page = &mut s.page_mut().shortcuts;
        (&mut page.recorder, Some(&mut page.filter))
    });
}

/// Makes one edit of the keys file, writes it and puts it to work: what it came to (`keysave::edit`, which the palette's rows use as well). A file that cannot be written
/// leaves the editor as it was, so the page never shows a key the window does not have.
pub fn shortcut_edit<H: PageView>(s: &mut H, edit: Edit) -> Event {
    if edit == Edit::ResetAll {
        return shortcuts_reset_all(s);
    }
    let at = keysave::at_of(&edit);
    let editor = match keys_editor(s) {
        Ok(editor) => editor,
        Err(why) => return Event::Declined { at, why },
    };
    match keysave::edit(editor, edit) {
        Ok((said, written)) => {
            s.set_keys(written.keymap, written.problems, written.stamp);
            Event::Applied { at, said }
        }
        Err(event) => event,
    }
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


/// A key while the page is recording: true when it was taken.
pub fn key<H: PageView>(s: &mut H, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let keyed = keysave::key_event(&s.page().shortcuts.recorder, s.page().shortcuts.editor.as_ref(), ev, tx);
    if keyed == Keyed::NotRecording {
        return false;
    }
    tx.instant();
    if let Keyed::Event(event) = keyed {
        shortcut_event(s, event, tx);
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

/// What a key's chip shows: words (a state, or the keys being recorded) or the key's caps.
enum Say<'a> {
    Words(String),
    Caps(&'a [String]),
}

/// What a key of the shortcut editor is to the keyboard: a stop of its card's group (Space or Enter acts) while no key is being recorded; while one is, it leaves every key to the recorder, which takes them all.
fn reach(e: El, free: bool, dark: bool) -> El {
    if free { e.focusable(true).press_on_return().preserve_focus_on_press(false).focus_inset(rundr_ui::theme::pal(dark)) } else { rundr_ui::buttons::leaves_keys(e) }
}

fn chip<H: PageView>(k: &Kit, key: String, label: String, shown: Say<'_>, on: bool, free: bool, press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    let c = &k.c;
    let mut caps = row().gap(4.0).center_y();
    caps = match shown {
        Say::Words(words) if on => caps.child(text(words).font(k.ty.ui_medium).color(c.text_base)),
        // A key not yet given is the quietest thing on the row: the dim ink of its card, the plain weight.
        Say::Words(words) => caps.child(text(words).font(rundr_ui::tokens::ty::UI).color(rundr_ui::tokens::colors(k.dark).dim(rundr_ui::tokens::On::LAYER1))),
        Say::Caps(keys) => caps.child(rundr_ui::widgets::key_caps(rundr_ui::theme::pal(k.dark), keys, rundr_ui::widgets::KeySize::Md, rundr_ui::widgets::KeyTone::Row)),
    };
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
    reach(e, free, k.dark)
}

fn small_icon<H: PageView>(k: &Kit, key: String, glyph: &'static rune::Icon, label: &str, free: bool, press: impl Fn(&mut H, &mut Tx) + 'static) -> El {
    let b = IconButton::new(glyph).control_size(ControlSize::Regular).variant(IconButtonVariant::GhostMuted).label(label.to_owned()).on_press_tx(press).build(k).key(key);
    rundr_ui::widgets::tip(reach(b, free, k.dark), label)
}

/// One command's row: its title, its keys as chips, `+` and the reset, and under it what the last change said.
fn command_row<H: PageView>(s: &H, k: &Kit, r: &Row) -> El {
    let c = &k.c;
    let id = r.id.clone();
    let free = s.page().shortcuts.recorder.recording().is_none();
    let mut chips = row().gap(2.0).center_y().justify_end().flex_wrap().max_w(360.0);
    if r.keys.is_empty() {
        let (words, on) = match s.page().shortcuts.recorder.recording() {
            Some((now, None, strokes)) if now == id => (record_words(strokes), true),
            _ => ("Unassigned".to_owned(), false),
        };
        let rid = id.clone();
        chips = chips.child(chip(k, format!("shortcut-{id}-new"), format!("{}: {words}", r.title), Say::Words(words), on, free, move |s: &mut H, tx| shortcut_event(s, Event::Press { id: rid.clone(), replacing: None }, tx)));
    }
    for (n, key) in r.keys.iter().enumerate() {
        let (words, on) = chip_words(s, &id, key);
        let (rid, kw) = (id.clone(), key.words.clone());
        chips = chips.child(chip(k, format!("shortcut-{id}-{n}"), format!("{}: {words}", r.title), if on { Say::Words(words) } else { Say::Caps(&key.caps) }, on, free, move |s: &mut H, tx| shortcut_event(s, Event::Press { id: rid.clone(), replacing: Some(kw.clone()) }, tx)));
        if on {
            let (rid, kw) = (id.clone(), key.words.clone());
            chips = chips.child(small_icon(k, format!("shortcut-{id}-{n}-unbind"), &ic::OUTLINE_TRASH, "Take this key off", free, move |s: &mut H, tx| shortcut_event(s, Event::Unbind { id: rid.clone(), words: kw.clone() }, tx)));
        }
    }
    if !r.keys.is_empty() {
        let rid = id.clone();
        let adding = s.page().shortcuts.recorder.recording().filter(|(now, replacing, _)| *now == id && replacing.is_none());
        if let Some((_, _, strokes)) = adding {
            chips = chips.child(text(record_words(strokes)).font(k.ty.ui_medium).color(c.text_base).key(format!("shortcut-{id}-adding")));
        } else {
            chips = chips.child(small_icon(k, format!("shortcut-{id}-add"), &ic::PLUS, "Add another key", free, move |s: &mut H, tx| shortcut_event(s, Event::Press { id: rid.clone(), replacing: None }, tx)));
        }
    }
    if r.changed {
        let rid = id.clone();
        chips = chips.child(small_icon(k, format!("shortcut-{id}-reset"), &ic::RESET, "Reset to the shipped keys", free, move |s: &mut H, tx| shortcut_event(s, Event::Reset { id: rid.clone() }, tx)));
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

/// A line of words under the page's bar: dim where it reports a change, in the danger words where it says why one was not made.
fn line_row(k: &Kit, key: &'static str, line: &Line) -> El {
    let (words, ink) = match line {
        Line::Done(words) => (words, rundr_ui::tokens::colors(k.dark).dim(rundr_ui::tokens::On::LAYER1)),
        Line::Failed(words) => (words, problem_ink(k)),
    };
    row().key(key).w_full().px(16.0).pb(10.0).gap(10.0).center_y().child(text(words.clone()).font(k.ty.small).color(ink).wrap().grow(1.0).shrink().min_w(0.0).key(format!("{key}-text")))
}

/// The words of a refusal on a settings card.
fn problem_ink(k: &Kit) -> rune::Color {
    rundr_ui::tokens::colors(k.dark).words_on(rundr_ui::tokens::Hue::Danger, rundr_ui::tokens::Surface::Layer1, rundr_ui::tokens::Ground::Base)
}

/// What the last change said, under its row.
fn notice_row<H: PageView>(k: &Kit, notice: Notice<'_>) -> El {
    let (words, danger) = notice.words();
    let ink = if danger { problem_ink(k) } else { rundr_ui::tokens::colors(k.dark).dim(rundr_ui::tokens::On::LAYER1) };
    let mut line = row().key("shortcut-notice").w_full().px(16.0).pb(10.0).gap(10.0).center_y().child(text(words).font(k.ty.small).color(ink).wrap().grow(1.0).shrink().min_w(0.0).key("shortcut-notice-text"));
    if matches!(notice, Notice::Clash { .. }) {
        line = line
            .child(Button::new("Cancel").variant(ButtonVariant::Ghost).control_size(ControlSize::Regular).on_press_tx(|s: &mut H, tx: &mut Tx| shortcut_event(s, Event::Dismiss, tx)).build(k).key("shortcut-clash-cancel"))
            .child(Button::new("Reassign").variant(ButtonVariant::Neutral).control_size(ControlSize::Regular).on_press_tx(|s: &mut H, tx: &mut Tx| shortcut_event(s, Event::Reassign, tx)).build(k).key("shortcut-clash-reassign"));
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
        Err(why) => return vec![rundr_settings::rows::card(k, "shortcuts-problem", vec![rundr_settings::rows::note("shortcuts-problem-row", text(format!("{why}. Fix the file by hand first; shortcuts are not changed from here while it does not read.")).font(k.ty.small).color(problem_ink(k)).wrap())])],
    };
    let query = query.trim();
    let mut out = Vec::new();
    let mut any = false;
    for area in Area::ALL {
        let rows: Vec<&Row> = all.iter().filter(|r| r.area() == area && (query.is_empty() || hit(r, query))).collect();
        if rows.is_empty() {
            continue;
        }
        any = true;
        out.push(rundr_settings::rows::heading(k, format!("shortcuts-group-{}", area.title()), area.title()));
        let mut card = col().key(format!("shortcuts-{}", area.title())).w_full().radius(rundr_ui::tokens::radius::CARD_INNER).fill(c.layer_01).clip_rounded(rundr_ui::tokens::radius::CARD_INNER).box_shadow(rundr_ui::tokens::elevation::ring_in(c.border_muted));
        for (i, r) in rows.into_iter().enumerate() {
            if i > 0 {
                card = card.child(col().w_full().px(16.0).child(rundr_ui::tokens::border::rule_h(c.border_base)));
            }
            card = card.child(command_row(s, k, r));
        }
        // The commands of an area are a list of items, so a real group: one Tab stop, and the arrows walk its keys and buttons (a page of some hundred Tab stops otherwise).
        out.push(rundr_ui::roving::list(card, area.title()));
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

/// "Reset all shortcuts?" while the recorder is asking ([`Recorder::Asking`]): the dialog of a confirm that destroys, open on Cancel. The file it replaces is kept beside it, and says so.
pub fn reset_all_dialog<H: PageView>(s: &H, k: &Kit) -> Vec<El> {
    if !matches!(s.page().shortcuts.recorder, Recorder::Asking) {
        return Vec::new();
    }
    let p = rundr_ui::theme::pal(k.dark);
    let words = "Every command goes back to its shipped keys. Your current keys.json is kept next to it, renamed with the time.";
    let spec = rundr_ui::dialog::Spec::new("shortcuts-reset-all", "Reset all shortcuts?", opencode_ui::dialog::DialogSize::Normal, |s: &mut H| {
        let _ = recorder::step(&mut s.page_mut().shortcuts.recorder, Event::Dismiss);
    })
    .body(text(words).font(rundr_ui::tokens::ty::BODY).color(p.muted).wrap().w_full().key("shortcuts-reset-detail"))
    .own_keys()
    .destroys(("shortcuts-reset-cancel", "shortcuts-reset-ok"), "Cancel", "Reset all shortcuts", |s: &mut H, tx: &mut Tx| shortcut_event(s, Event::ConfirmResetAll, tx));
    rundr_ui::dialog::layer(s, p, s.window_size(), spec)
}
