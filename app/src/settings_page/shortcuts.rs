//! Settings › Shortcuts: every command with the keys it has now (the window's, a terminal's and the Changes view's, its sequences included), a search, and the
//! recording of a new key. Press a key of a row to record its replacement (Escape stops, Backspace takes the key off), `+` adds another key to the row, a key
//! that starts a sequence of the Changes view (`space`, `g`, `]`) goes on recording until the sequence is complete (Enter takes what is typed as it is).
//! Another command's key is refused naming it, and the person may give it over; a key the Changes view's grammar would make mean two things in two modes is
//! refused with the reason. What is chosen is written to `keys.json` (`keyedit`) and put to work at once. Layout after OpenCode's Shortcuts page
//! (`features/settings/src/pages/shortcuts.rs`: the Idle, Saved and Recording states and the Stroke, Backspace and Escape events).

use super::rows::{self, CARD_RADIUS, ROW_MIN};
use crate::keyedit::{Editor, Group, Press, Refusal, Row, Stroke, stroke_of};
use crate::state::Rundr;
use crate::views::keycaps;
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Keybind, Kit, TextInput};
use rune_theme_opencode::icons as ic;

/// What the page is doing about a key.
#[derive(Clone, Debug, PartialEq)]
pub enum Capture {
    Idle,
    /// The next keys become command `id`'s: the key whose words are `replacing` (or none: one more), the strokes typed so far.
    Recording { id: String, replacing: Option<String>, strokes: Vec<Stroke> },
}

/// What the last change said, under the row it was about.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Done(String),
    Refused(String),
    /// A key another command has: give it over?
    Clash { title: String, key: String, strokes: Vec<Stroke>, replacing: Option<String> },
}

pub struct State {
    pub filter: TextEdit,
    pub capture: Capture,
    /// Which row the notice is about, and what it says.
    pub notice: Option<(String, Notice)>,
    /// The person's keys file as the editor holds it; read when first needed and again when the file changes on disk.
    pub editor: Option<Editor>,
}

impl Default for State {
    fn default() -> Self {
        State { filter: TextEdit::new(""), capture: Capture::Idle, notice: None, editor: None }
    }
}

impl State {
    #[cfg(test)]
    pub fn recording(&self) -> Option<&str> {
        match &self.capture {
            Capture::Recording { id, .. } => Some(id),
            Capture::Idle => None,
        }
    }
}

impl Rundr {
    /// The editor over the keys file: read now if it has not been.
    fn keys_editor(&mut self) -> Result<&mut Editor, String> {
        if self.page.shortcuts.editor.is_none() {
            let text = std::fs::read_to_string(crate::settings::file("keys.json")).unwrap_or_default();
            self.page.shortcuts.editor = Some(Editor::new(&text)?);
        }
        Ok(self.page.shortcuts.editor.as_mut().expect("just made"))
    }

    /// The editor's rows, or why there are none.
    pub fn shortcut_rows(&mut self) -> Result<Vec<Row>, String> {
        Ok(self.keys_editor()?.rows())
    }

    /// Writes the editor's file and makes its keys the window's.
    fn keys_apply(&mut self) {
        let Some(editor) = self.page.shortcuts.editor.clone() else { return };
        let path = crate::settings::file("keys.json");
        let text = editor.text();
        if editor.is_default() && !path.exists() {
            // Nothing to keep: no file is made for a person who changed nothing (or changed it all back).
        } else if !crate::settings::write_atomic(&path, &text) {
            self.page.shortcuts.notice = Some((String::new(), Notice::Refused("keys.json could not be written".into())));
            return;
        }
        self.keys_stamp = crate::settings::mtime(&path);
        let (keymap, problems) = editor.keymap();
        self.set_keymap(keymap);
        self.keys_problems = problems;
    }

    /// Starts recording for `id`: its key `replacing`, or one more.
    pub fn shortcut_record(&mut self, id: &str, replacing: Option<String>, tx: &mut Tx) {
        let same = matches!(&self.page.shortcuts.capture, Capture::Recording { id: now, replacing: r, .. } if now == id && *r == replacing);
        self.page.shortcuts.notice = None;
        if same {
            self.page.shortcuts.capture = Capture::Idle;
            return;
        }
        // Nothing holds the keyboard now, so every key reaches the recorder (a focused button would take Space and Enter).
        tx.blur();
        self.page.shortcuts.filter.focused = false;
        self.page.shortcuts.capture = Capture::Recording { id: id.to_owned(), replacing, strokes: Vec::new() };
    }

    /// Takes a key off a command.
    pub fn shortcut_unbind(&mut self, id: &str, words: &str) {
        self.page.shortcuts.capture = Capture::Idle;
        match self.keys_editor() {
            Ok(editor) => {
                editor.remove(id, words);
                self.keys_apply();
                self.page.shortcuts.notice = Some((id.to_owned(), Notice::Done(format!("{} has one key fewer", crate::keyedit::title_of(id)))));
            }
            Err(e) => self.page.shortcuts.notice = Some((id.to_owned(), Notice::Refused(e))),
        }
    }

    /// Gives a command its shipped keys back.
    pub fn shortcut_reset(&mut self, id: &str) {
        self.page.shortcuts.capture = Capture::Idle;
        match self.keys_editor() {
            Ok(editor) => {
                let said = editor.reset_one(id);
                self.keys_apply();
                self.page.shortcuts.notice = Some((id.to_owned(), Notice::Done(said)));
            }
            Err(e) => self.page.shortcuts.notice = Some((id.to_owned(), Notice::Refused(e))),
        }
    }

    /// Every key as shipped. The file it replaces is kept beside it (`keys.old-<time>.json`).
    pub fn shortcuts_reset_all(&mut self) {
        self.page.shortcuts.capture = Capture::Idle;
        let path = crate::settings::file("keys.json");
        if path.exists() && !crate::scenes::requested() {
            let _ = std::fs::rename(&path, path.with_extension(format!("old-{}", rundr_core::model::now_ms())));
        }
        let mut editor = self.page.shortcuts.editor.take().unwrap_or_else(|| Editor::new("").expect("an empty file reads"));
        editor.reset_all();
        self.page.shortcuts.editor = Some(editor);
        let (keymap, problems) = (crate::keys::Keymap::defaults(), Vec::new());
        self.set_keymap(keymap);
        self.keys_problems = problems;
        self.keys_stamp = crate::settings::mtime(&path);
        self.page.shortcuts.notice = Some((String::new(), Notice::Done("Every shortcut is back to its shipped keys".into())));
    }

    /// Commits `strokes` for `id`, over `replacing`: refused or done, said under the row.
    fn shortcut_commit(&mut self, id: &str, replacing: Option<String>, strokes: Vec<Stroke>, reassign: bool) {
        let result = match self.keys_editor() {
            Ok(editor) => editor.set(id, replacing.as_deref(), &strokes, reassign),
            Err(e) => Err(Refusal::Said(e)),
        };
        match result {
            Ok(said) => {
                self.keys_apply();
                self.page.shortcuts.capture = Capture::Idle;
                self.page.shortcuts.notice = Some((id.to_owned(), Notice::Done(said)));
            }
            Err(Refusal::Clash { title, key, .. }) => {
                self.page.shortcuts.capture = Capture::Idle;
                self.page.shortcuts.notice = Some((id.to_owned(), Notice::Clash { title, key, strokes, replacing }));
            }
            Err(Refusal::Said(words)) => {
                // Still recording: the next key tries again.
                let keep = strokes.len() > 1;
                self.page.shortcuts.capture = Capture::Recording { id: id.to_owned(), replacing, strokes: if keep { strokes[..strokes.len() - 1].to_vec() } else { Vec::new() } };
                self.page.shortcuts.notice = Some((id.to_owned(), Notice::Refused(words)));
            }
        }
    }

    /// The Reassign button of a clash.
    pub fn shortcut_reassign(&mut self) {
        let Some((id, Notice::Clash { strokes, replacing, .. })) = self.page.shortcuts.notice.clone() else { return };
        self.shortcut_commit(&id, replacing, strokes, true);
    }

    pub fn shortcut_dismiss(&mut self) {
        self.page.shortcuts.notice = None;
    }
}

/// Whether the strokes typed so far start a longer sequence of the Changes view: recording goes on for the next key.
fn is_leader(strokes: &[Stroke]) -> bool {
    let Some(tokens) = strokes.iter().map(|s| s.token.clone()).collect::<Option<Vec<String>>>() else { return false };
    crate::change::keys::table().iter().any(|(seq, _)| seq.len() > tokens.len() && seq[..tokens.len()] == tokens[..])
}

/// A key while the page is recording: true when it was taken.
pub fn key(s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Capture::Recording { id, replacing, mut strokes } = s.page.shortcuts.capture.clone() else { return false };
    tx.instant();
    let bare = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.shift || ev.mods.logo);
    match &ev.key {
        Key::Escape => {
            s.page.shortcuts.capture = Capture::Idle;
            s.page.shortcuts.notice = None;
        }
        Key::Backspace | Key::Delete if bare => {
            if strokes.pop().is_some() {
                s.page.shortcuts.capture = Capture::Recording { id, replacing, strokes };
            } else if let Some(words) = replacing {
                s.shortcut_unbind(&id, &words);
            }
        }
        Key::Enter if bare && !strokes.is_empty() => s.shortcut_commit(&id, replacing, strokes, false),
        Key::Modifier { .. } => {}
        _ => {
            let Some(stroke) = stroke_of(ev, tx) else { return true };
            strokes.push(stroke);
            let changes = s.shortcut_rows().ok().and_then(|rows| rows.into_iter().find(|r| r.id == id)).is_some_and(|r| r.group == Group::Changes);
            if changes && strokes.len() < crate::keyedit::MAX_STROKES && is_leader(&strokes) {
                s.page.shortcuts.capture = Capture::Recording { id, replacing, strokes };
                s.page.shortcuts.notice = None;
            } else {
                s.shortcut_commit(&id, replacing, strokes, false);
            }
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
fn chip_words(s: &Rundr, id: &str, key: &Press) -> (String, bool) {
    match &s.page.shortcuts.capture {
        Capture::Recording { id: now, replacing, strokes } if now == id && replacing.as_deref() == Some(key.words.as_str()) => (record_words(strokes), true),
        _ => (key.label.clone(), false),
    }
}

fn record_words(strokes: &[Stroke]) -> String {
    if strokes.is_empty() { "Press keys\u{2026}".to_owned() } else { format!("{} \u{2026}", strokes.iter().map(|s| s.token.clone().unwrap_or_else(|| s.chord.label())).collect::<Vec<_>>().join(" ")) }
}

fn chip(k: &Kit, key: String, label: String, words: String, on: bool, muted: bool, press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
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
        .center_y()
        .radius(6.0)
        .fill(if on { c.pressed } else { rune::Color::TRANSPARENT })
        .hover(if on { c.pressed } else { c.hover })
        .on_press_tx(press)
        .child(caps);
    crate::change::view::leaves_keys(e)
}

fn small_icon(k: &Kit, key: String, glyph: &'static rune::Icon, label: &str, press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    let b = IconButton::new(glyph).control_size(ControlSize::Small).variant(IconButtonVariant::GhostMuted).label(label.to_owned()).on_press_tx(press).build(k).key(key);
    crate::views::tip(crate::change::view::leaves_keys(b), label)
}

/// One command's row: its title, its keys as chips, `+` and the reset, and under it what the last change said.
fn command_row(s: &Rundr, k: &Kit, r: &Row) -> El {
    let c = &k.c;
    let id = r.id.clone();
    let mut chips = row().gap(2.0).center_y().justify_end().flex_wrap().max_w(360.0);
    if r.keys.is_empty() {
        let (words, on) = match &s.page.shortcuts.capture {
            Capture::Recording { id: now, replacing: None, strokes } if *now == id => (record_words(strokes), true),
            _ => ("Unassigned".to_owned(), false),
        };
        let rid = id.clone();
        chips = chips.child(chip(k, format!("shortcut-{id}-new"), format!("{}: {words}", r.title), words, on, true, move |s, tx| s.shortcut_record(&rid, None, tx)));
    }
    for (n, key) in r.keys.iter().enumerate() {
        let (words, on) = chip_words(s, &id, key);
        let (rid, kw) = (id.clone(), key.words.clone());
        chips = chips.child(chip(k, format!("shortcut-{id}-{n}"), format!("{}: {words}", r.title), words, on, on, move |s, tx| s.shortcut_record(&rid, Some(kw.clone()), tx)));
        if on {
            let (rid, kw) = (id.clone(), key.words.clone());
            chips = chips.child(small_icon(k, format!("shortcut-{id}-{n}-unbind"), &ic::OUTLINE_TRASH, "Take this key off", move |s, _tx| s.shortcut_unbind(&rid, &kw)));
        }
    }
    if !r.keys.is_empty() {
        let rid = id.clone();
        let adding = matches!(&s.page.shortcuts.capture, Capture::Recording { id: now, replacing: None, .. } if *now == id);
        if adding {
            let strokes = match &s.page.shortcuts.capture {
                Capture::Recording { strokes, .. } => strokes.clone(),
                Capture::Idle => Vec::new(),
            };
            chips = chips.child(text(record_words(&strokes)).font(k.ty.ui_medium).color(c.text_base).key(format!("shortcut-{id}-adding")));
        } else {
            chips = chips.child(small_icon(k, format!("shortcut-{id}-add"), &ic::PLUS, "Add another key", move |s, tx| s.shortcut_record(&rid, None, tx)));
        }
    }
    if r.changed {
        let rid = id.clone();
        chips = chips.child(small_icon(k, format!("shortcut-{id}-reset"), &ic::RESET, "Reset to the shipped keys", move |s, _tx| s.shortcut_reset(&rid)));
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
        .fill(if matches!(&s.page.shortcuts.capture, Capture::Recording { id: now, .. } if *now == id) { c.layer_02 } else { rune::Color::TRANSPARENT })
        .child(text(r.title.clone()).font(k.ty.ui).color(c.text_base).grow(1.0).shrink().min_w(0.0).truncate().help_when_truncated(r.title.clone()).key(format!("shortcut-{id}-title")))
        .child(chips);
    match &s.page.shortcuts.notice {
        Some((nid, notice)) if *nid == id => col().key(format!("shortcut-{id}-block")).w_full().child(head).child(notice_row(k, notice)),
        _ => col().key(format!("shortcut-{id}-block")).w_full().child(head),
    }
}

/// What the last change said, under its row.
fn notice_row(k: &Kit, notice: &Notice) -> El {
    let c = &k.c;
    let (words, ink) = match notice {
        Notice::Done(words) => (words.clone(), c.text_muted),
        Notice::Refused(words) => (words.clone(), c.danger.fg),
        Notice::Clash { title, key, .. } => (format!("{key} is already {title}. Give it to this command instead?"), c.danger.fg),
    };
    let mut line = row().key("shortcut-notice").w_full().px(16.0).pb(10.0).gap(10.0).center_y().child(text(words).font(k.ty.small).color(ink).wrap().grow(1.0).shrink().min_w(0.0).key("shortcut-notice-text"));
    if matches!(notice, Notice::Clash { .. }) {
        line = line
            .child(Button::new("Cancel").variant(ButtonVariant::Ghost).control_size(ControlSize::Small).on_press(|s: &mut Rundr| s.shortcut_dismiss()).build(k).key("shortcut-clash-cancel"))
            .child(Button::new("Reassign").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press(|s: &mut Rundr| s.shortcut_reassign()).build(k).key("shortcut-clash-reassign"));
    }
    line
}

/// The page's own body: the search, then each group's card. A file that does not read says so instead.
pub fn build(s: &Rundr, k: &Kit, query: &str) -> Vec<El> {
    let c = &k.c;
    let mut editor = s.page.shortcuts.editor.clone();
    let loaded = match &mut editor {
        Some(e) => Ok(e.rows()),
        None => match Editor::new(&std::fs::read_to_string(crate::settings::file("keys.json")).unwrap_or_default()) {
            Ok(e) => Ok(e.rows()),
            Err(e) => Err(e),
        },
    };
    let all = match loaded {
        Ok(all) => all,
        Err(why) => return vec![rows::card(k, "shortcuts-problem", vec![rows::note("shortcuts-problem-row", text(format!("{why}. Fix the file by hand first; shortcuts are not changed from here while it does not read.")).font(k.ty.small).color(c.danger.fg).wrap())])],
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
        out.push(rows::heading(k, format!("shortcuts-group-{}", group.title()), group.title()));
        let mut card = col().key(format!("shortcuts-{}", group.title())).w_full().radius(CARD_RADIUS).fill(c.layer_01).clip_rounded(CARD_RADIUS);
        for (i, r) in rows.into_iter().enumerate() {
            if i > 0 {
                card = card.child(el().w_full().h(1.0).fill(c.border_weak).a11y_hidden());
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
pub fn head(s: &Rundr, k: &Kit) -> El {
    let changed = s.page.shortcuts.editor.as_ref().map_or_else(|| std::fs::read_to_string(crate::settings::file("keys.json")).ok().and_then(|t| Editor::new(&t).ok()).is_some_and(|e| !e.is_default()), |e| !e.is_default());
    let search = TextInput::new(&s.page.shortcuts.filter)
        .placeholder("Search shortcuts")
        .label("Search shortcuts")
        .leading_icon(&ic::MAGNIFYING_GLASS)
        .on_edit(|s: &mut Rundr| &mut s.page.shortcuts.filter)
        .on_key(|_: &mut Rundr, _: &KeyEvent, _: &mut Tx| false)
        .build(k)
        .key("shortcuts-search");
    let reset = Button::new("Reset all")
        .variant(ButtonVariant::Neutral)
        .disabled(!changed)
        .on_press(|s: &mut Rundr| s.shortcuts_reset_all())
        .build(k)
        .key("shortcuts-reset-all");
    row().key("shortcuts-head").w_full().gap(12.0).center_y().child(search.grow(1.0).min_w(0.0)).child(reset)
}
