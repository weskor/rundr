//! What the Change view puts over or among its rows besides code: the composer and the saved notes (rows among the lines),
//! the notes list, the repository search and the closing summary (kit dialogs), the file picker (the kit's `Combobox`) and
//! the header of an open file buffer. The state and the rules are `note`, `layers` and `files`; this is how they look.

use super::files::{Files, GrepRow};
use super::layers::Panel;
use super::layout::{self, GAP, ICON, TEXT_PAD, TRAIL, space};
use super::fence;
use super::steps::Check;
use super::view::{self, COMPOSE_INPUT, GREP_INPUT, Look, cursor_mark, pinned, step_mark};
use super::{ChangeView, note::Target};
use crate::state::Rundr;
use crate::views;
use rune::{Color, Cursor, El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Combobox, ControlSize, Dialog, IconButton, IconButtonVariant, Kit, TextArea, TextInput};
use rundr_explain::coverage::{LookEntry, Standing};
use rundr_explain::model::NoteScope;
use rune_theme_opencode::file_icons;
use rune_theme_opencode::icons as ic;

/// The platform's chord that adds a note, as the composer says it.
const ADD_CHORD: &str = if cfg!(target_os = "macos") { "\u{2318}\u{21a9}" } else { "Ctrl Enter" };

// ---- among the rows ----------------------------------------------------------------------------------------------

/// Columns bar, A and B of a row that is not a line of code and has no height of its own: empty room, so the text starts in
/// column C like every other row's.
fn grid_room(v: &ChangeView, l: &Look) -> El {
    row().key("lead").w(layout::grid_w(l.adv, v.gutter_digits(), l.bar, l.cells())).self_stretch().a11y_hidden()
}

/// A saved note: a card in column C under the line (or the hunk's header) it is on. The cursor on it shows the keys that edit
/// and delete it.
pub(super) fn saved_row(v: &ChangeView, l: &Look, n: usize, here: bool, view_w: f32) -> El {
    let Some(note) = v.notes.get(n) else { return col() };
    let body = note.body.clone();
    // The card's head is always where the note is: `parse.rs:41–43` for lines, `parse.rs · hunk` for a hunk (the notes list and the export have the whole path).
    let base = note.path.rsplit('/').next().unwrap_or(&note.path).to_owned();
    let place = match note.scope {
        NoteScope::Hunk => format!("{base} \u{b7} hunk"),
        NoteScope::Line => v.note_line(n).map_or(base, |(anchor, _)| anchor.rsplit_once('/').map_or(anchor.clone(), |(_, rest)| rest.to_owned())),
    };
    // A note written in a commit's view: said, since it is edited there and not here.
    let origin = v.note_origin(n);
    let mut card = col().key("note").grow(1.0).min_w(0.0).max_w(layout::CARD_MEASURE).gap(space::XS).px(space::MD).py(space::SM).radius(l.radius.md).fill(l.card).border(space::HAIR, l.border);
    card = card.child(text(place).font(l.word).color(l.muted).key("place"));
    if let Some(origin) = &origin {
        card = card.child(text(origin.clone()).font(l.small).color(l.muted).key("commit"));
    }
    card = card.child(text(body.clone()).font(l.dir).color(l.text).wrap().key("body"));
    if let Some(words) = super::sendview::sent_words(&note, rundr_core::model::now_ms()) {
        card = card.child(text(words).font(l.small).color(l.faint).key("sent"));
    }
    if here {
        let hint = if origin.is_some() { "Edit it in that commit" } else { "e edit \u{b7} d d delete" };
        card = card.child(text(hint).font(l.small).color(l.faint).key("hint"));
    }
    let inner = row().key("inner").w_full().items_stretch().child(grid_room(v, l)).child(row().key("cell").grow(1.0).min_w(0.0).pl(TEXT_PAD).pr(TRAIL).py(space::XS).child(card));
    let r = row().w_full().fill(if here { l.cursor } else { l.bg }).role("note").label(format!("Note: {body}")).child(pinned(inner, view_w));
    if here { r.child(cursor_mark(l)) } else { r }
}

/// The composer: a multiline field under the line the note is on, then "Add note" and "Cancel" (in that order, which is the
/// order Tab visits them in after the field).
pub(super) fn compose_row(s: &Rundr, v: &ChangeView, l: &Look, k: &Kit, view_w: f32) -> El {
    let what = match v.compose.map(|c| c.target) {
        Some(Target::Lines { start, end, .. }) if end > start => format!("Note on {} lines", end - start + 1),
        Some(Target::Lines { .. }) => "Note on the line".to_owned(),
        _ => "Note on the hunk".to_owned(),
    };
    let editing = v.compose.is_some_and(|c| c.existing.is_some());
    let input = TextArea::new(&s.change_note_edit)
        .placeholder("Add a note\u{2026}")
        .label(what.clone())
        .width(None)
        .auto_grow(2, 8)
        .on_edit(|s: &mut Rundr| &mut s.change_note_edit)
        // The kit's field submits on Return; here Return is a newline, and the platform's chord (Command or Ctrl with Return) adds.
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape if !tx.key_repeat() => {
                s.change_compose_cancel(tx);
                true
            }
            Key::Enter if ev.mods.cmd || ev.mods.ctrl || ev.mods.logo => {
                if !tx.key_repeat() {
                    s.change_compose_add(tx);
                }
                true
            }
            Key::Enter if !ev.mods.shift && !ev.mods.alt => {
                s.change_note_edit.insert("\n");
                true
            }
            _ => false,
        })
        .build(k)
        // The kit's field pads 8; the card's text is on the same line in all three cards under a line (column C + 12).
        .px(space::MD)
        .key(COMPOSE_INPUT);
    let add = Button::new(if editing { "Save note" } else { "Add note" })
        .control_size(ControlSize::Small)
        .variant(ButtonVariant::Contrast)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_compose_add(tx))
        .build(k)
        .key("compose-add");
    let cancel = Button::new("Cancel").control_size(ControlSize::Small).variant(ButtonVariant::Neutral).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_compose_cancel(tx)).build(k).key("compose-cancel");
    let hint = text(format!("{ADD_CHORD} adds \u{b7} Escape cancels")).font(l.word).color(l.faint).single_line().key("compose-hint");
    let buttons = row().key("buttons").w_full().items_center().gap(GAP).child(add).child(cancel);
    let buttons = buttons.child(row().key("space").grow(1.0).a11y_hidden());
    let buttons = if v.ask_composer().is_some() { buttons.child(super::askview::composer_button(k)) } else { buttons };
    let buttons = buttons.child(hint);
    let card = col().key("composer").grow(1.0).min_w(0.0).max_w(layout::CARD_MEASURE).gap(space::SM).child(input).child(buttons);
    let cell = row().key("cell").grow(1.0).min_w(0.0).pl(TEXT_PAD).pr(TRAIL).py(space::SM).child(card);
    let inner = row().key("inner").w_full().items_stretch().child(grid_room(v, l)).child(cell);
    row().w_full().fill(l.bg).role("group").label(what).child(pinned(inner, view_w))
}

/// Above the rows while a whole file is open: which file, and what the keys do.
pub(super) fn buffer_head(v: &ChangeView, l: &Look, k: &Kit) -> Option<El> {
    let buffer = v.buffer.as_ref()?;
    let (dir, name) = buffer.path.rsplit_once('/').map_or(("", buffer.path.as_str()), |(d, n)| (&buffer.path[..d.len() + 1], n));
    let mut path = row().key("path").items_center().min_w(0.0).shrink();
    if !dir.is_empty() {
        path = path.child(text(dir.to_owned()).font(l.dir).color(l.muted).truncate_head().min_w(0.0).shrink().key("dir"));
    }
    path = path.child(text(name.to_owned()).font(l.label).color(l.text).key("name"));
    let said = if buffer.truncated { "start of the file at the head" } else { "whole file at the head" };
    let kind = icon(file_icons::file(&buffer.path), ICON).key("file-icon").a11y_hidden();
    let head = row()
        .key("buffer-head")
        .w_full()
        .h(layout::band::SECOND)
        .px(space::INSET)
        .gap(GAP)
        .items_center()
        .fill(l.header_bg)
        .child(kind)
        .child(path)
        .child(text(said).font(l.small).color(l.faint).single_line().key("buffer-said"))
        .children(buffer.truncated.then(|| super::caveat::mark(k, super::caveat::KEY_BUFFER, super::caveat::buffer())))
        .child(row().key("space").grow(1.0).a11y_hidden())
        .child(text("q back to the diff").font(l.small).color(l.faint).single_line().key("buffer-back"));
    Some(col().key("buffer").w_full().child(head).child(el().key("rule").w_full().h(space::HAIR).fill(l.border).a11y_hidden()))
}

// ---- the file picker ----------------------------------------------------------------------------------------------

/// The header's "Go to file" button (the search glyph: the arrow out of a box is "open elsewhere", which this is not), and the popover the kit's
/// combobox opens under it: every file of the repository at the head,
/// fuzzy-searched with the kit's own scoring, the ones this change touches marked with their `+N \u{2212}M`.
pub(super) fn picker(s: &Rundr, v: &ChangeView, k: &Kit, layer: &mut Vec<El>) -> El {
    let trigger = IconButton::new(&ic::MAGNIFYING_GLASS)
        .control_size(super::header::TOOL)
        .variant(IconButtonVariant::GhostMuted)
        .label("Go to file")
        .expanded(s.change_picker.is_open())
        .build(k)
        .key("change-files");
    let trigger = views::tip_keys(&s.keymap, super::view::leaves_keys(trigger), "Go to file", Some("change.files"));
    let empty = match &v.files.state {
        Files::NotAsked | Files::Loading => "Reading the files\u{2026}".to_owned(),
        Files::Failed(message) => message.clone(),
        Files::Ready => "No file matches".to_owned(),
    };
    Combobox::new("change-files-picker", &s.change_picker, &v.files.options, |s: &mut Rundr| &mut s.change_picker)
        .label("Go to file")
        .search_placeholder("Go to file\u{2026}")
        .empty_message(empty)
        .width(320.0)
        .max_height(336.0)
        .placement(rune_kit::Placement::BottomEnd)
        .trigger(trigger)
        .on_choose(|s: &mut Rundr, id: &str, tx: &mut Tx| s.change_open_file(id, None, tx))
        .build(k, layer)
}

// ---- the dialogs --------------------------------------------------------------------------------------------------

pub(super) fn build(s: &Rundr, v: &ChangeView, k: &Kit, layer: &mut Vec<El>) {
    match v.panel {
        Panel::None => {}
        Panel::Notes { active } => notes_list(s, v, k, active, layer),
        Panel::Grep => grep(s, v, k, layer),
        Panel::Summary { active } => summary(s, v, k, active, layer),
    }
}

fn dialog(key: &str, title: &str, width: f32) -> Dialog {
    Dialog::new(key, title).width(width).open(true).on_close(|s: &mut Rundr| s.change_panel_close())
}

/// A list the panel's keys act on. It takes the keyboard when the panel opens (a dialog would otherwise put it on its close button,
/// which Enter would press) and hands every key to the view, whose keys `j`, `k`, `Enter`, `e` and `d d` they are; Tab it leaves to
/// the focus order.
pub(super) fn keyed(list: El) -> El {
    list.role("list").focusable(true).on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.change_key(ev, tx))
}

/// The keys a panel answers to, as one quiet line under its list.
pub(super) fn keys_line(k: &Kit, key: &'static str, said: &str) -> El {
    row().key(key).w_full().px(layout::dialog::PAD).py(space::SM).child(text(said.to_owned()).font(k.ty.small).color(k.c.text_faint))
}

/// One row of a panel's list: `active` is the one the keys are on.
pub(super) fn list_row(k: &Kit, key: String, active: bool) -> El {
    row().key(key).w_full().min_h(layout::row::LIST).px(space::MD).gap(space::SM).items_center().radius(k.radius.md).fill(if active { k.c.layer_02 } else { Color::TRANSPARENT }).hover(k.c.hover).cursor(Cursor::Pointer).role("button")
}

/// The footer of a dialog, the last row of every one (SPEC §5): `layout::dialog::PAD` above and below (`FOOTER_H` for a Regular button), the
/// `buttons` trailing in the order `[Cancel] [Primary]` with `space::SM` between, `lead` (a caption, the keys hint, or the action that clears or
/// resets) leading, and a rule above it only when `rule` says the body scrolls. `key` names the row of buttons.
pub(super) fn footer(k: &Kit, key: &'static str, lead: Option<El>, buttons: impl IntoIterator<Item = El>, rule: bool) -> El {
    let lead = match lead {
        Some(lead) => row().key("footer-lead").grow(1.0).min_w(0.0).items_center().child(lead),
        None => row().key("space").grow(1.0).a11y_hidden(),
    };
    let bar = row().key(key).w_full().px(layout::dialog::PAD).py(layout::dialog::PAD).gap(space::SM).items_center().child(lead).children(buttons);
    if rule { col().w_full().child(el().key("rule").w_full().h(space::HAIR).fill(k.c.border_weak).a11y_hidden()).child(bar) } else { bar }
}

fn notes_list(s: &Rundr, v: &ChangeView, k: &Kit, active: usize, layer: &mut Vec<El>) {
    let c = &k.c;
    let listed = v.listed_notes();
    let active = active.min(listed.len().saturating_sub(1));
    let mut rows: Vec<El> = Vec::new();
    for (pos, n) in listed.iter().copied().enumerate() {
        let Some((anchor, body)) = v.note_line(n) else { continue };
        let here = pos == active;
        let mut head = row().key("note-head").w_full().gap(space::SM).items_center().child(text(anchor.clone()).font(k.ty.ui_medium).color(c.text_base).truncate_head().key("anchor").min_w(0.0));
        let unanchored = v.note_unanchored(n);
        if unanchored {
            // Its hunk is not in the diff any more: the note is kept, and says where it was.
            head = head.child(text("unanchored").font(k.ty.small).color(c.text_faint).single_line().key("unanchored"));
        }
        // Written in a commit's view: on its line here when it has one, else listed under its commit.
        let origin = v.note_origin(n);
        if let Some(origin) = &origin {
            head = head.child(text(origin.clone()).font(k.ty.small).color(c.text_faint).single_line().key("commit"));
        }
        if let Some(words) = v.notes.get(n).and_then(|note| super::sendview::sent_words(&note, rundr_core::model::now_ms())) {
            head = head.child(text(words).font(k.ty.small).color(c.text_faint).single_line().key("sent"));
        }
        let words = col().key("words").grow(1.0).min_w(0.0).child(head).child(text(body.clone()).font(k.ty.ui).color(c.text_muted).wrap().key("body"));
        let mut r = list_row(k, format!("notes-row-{pos}"), here).min_h(layout::row::TWO_LINE).items_start().label(format!("{anchor}{}{}: {body}", if unanchored { " (unanchored)" } else { "" }, origin.as_ref().map_or(String::new(), |o| format!(" ({o})")))).child(words).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
            if let Some(id) = s.change_front().map(str::to_owned) {
                s.change_jump_note(&id, n, tx);
            }
        });
        if here {
            r = r.child(el().key("mark").absolute(0.0, (layout::row::TWO_LINE - layout::control::SMALL) / 2.0).w(space::NUDGE).h(layout::control::SMALL).radius(layout::radius::MARK).fill(c.border_focus).a11y_hidden());
        }
        rows.push(r);
    }
    let body = if rows.is_empty() {
        col().key("notes-empty").w_full().px(layout::dialog::PAD).pb(layout::dialog::PAD).child(text("No notes yet. Press c on a line to write one.").font(k.ty.ui).color(c.text_muted))
    } else {
        keyed(col().key("notes-list").w_full().px(space::XS).pb(space::SM).max_h(360.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(rows))
    };
    // The actions on the notes, as the summary has them: "Send review…", where sending is allowed (Settings; it opens a preview and sends nothing itself),
    // and "Export notes", which writes notes.md and copies it. With no note there is nothing to do with.
    let send = s.change_front().and_then(|id| super::sendview::button(s, k, id));
    let count = listed.len();
    let title = if count == 1 { "1 note".to_owned() } else { format!("{count} notes") };
    let count_line = row().key("notes-count").w_full().px(layout::dialog::PAD).pb(space::SM).child(text(title).font(k.ty.small).color(c.text_faint).single_line());
    let keys = text("j k move \u{b7} Enter jumps to the note \u{b7} e edits \u{b7} d d deletes \u{b7} space e summary \u{b7} Escape closes".to_owned()).font(k.ty.small).color(c.text_faint).wrap().min_w(0.0).key("notes-keys");
    // The footer is the summary's: a rule, the keys where it has its caption, and "Send review…" then "Export notes" trailing. With no note there is nothing to act on.
    let buttons: Vec<El> = if count > 0 {
        let export = Button::new("Export notes").variant(ButtonVariant::Contrast).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_export(tx)).build(k).key("export");
        send.into_iter().chain([export]).collect()
    } else {
        Vec::new()
    };
    dialog("change-notes", "Notes", layout::dialog::L).fit().child(fence::fenced([count_line], body, Some(footer(k, "notes-actions", Some(keys), buttons, true)))).build(k, layer);
}

/// The grouped results of the repository search, and its state in words.
fn grep(s: &Rundr, v: &ChangeView, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let g = &v.grep;
    let input = TextInput::new(&s.change_grep_edit)
        .placeholder("Search the repository\u{2026}  (re: for a regular expression)")
        .label("Search the repository")
        .leading_icon(&ic::MAGNIFYING_GLASS)
        .large()
        .on_edit(|s: &mut Rundr| &mut s.change_grep_edit)
        .on_change(|s: &mut Rundr, _tx: &mut Tx| s.change_grep_edited())
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.change_grep_key(ev, tx))
        .build(k)
        .key(GREP_INPUT);
    let digits = g.found.as_ref().and_then(|f| f.matches.iter().map(|m| m.line).max()).map_or(1, |n| n.ilog10() + 1);
    let number_w = (digits as f32 * 7.8 + 8.0).ceil();
    let mut rows: Vec<El> = Vec::new();
    for (at, grouped) in g.rows().into_iter().enumerate() {
        match grouped {
            GrepRow::Head { path, count } => {
                let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                let dir = path[..path.len() - name.len()].to_owned();
                rows.push(
                    row()
                        .key(view::grep_row_key(at))
                        .w_full()
                        .px(space::MD)
                        .pt(space::SM)
                        .gap(space::XS)
                        .items_center()
                        .child(icon(file_icons::file(&path), layout::icon::SMALL).color(c.icon_base).a11y_hidden())
                        .child(text(dir).font(k.ty.small).color(c.text_muted).truncate_head().min_w(0.0).shrink().key("dir"))
                        .child(text(name).font(k.ty.small_medium).color(c.text_base).single_line().key("name"))
                        .child(text(count.to_string()).font(k.ty.small).color(c.text_faint).single_line()),
                );
            }
            GrepRow::Hit(n) => {
                let Some(hit) = g.hit(n) else { continue };
                let line = hit.line;
                let shown = hit.text.trim().to_owned();
                let r = list_row(k, view::grep_row_key(at), n == g.active)
                    .label(format!("{} line {line}: {shown}", hit.path))
                    .child(text(line.to_string()).font(k.ty.mono).color(c.text_faint).single_line().w(number_w).key("line"))
                    .child(text(shown).font(k.ty.mono).color(c.text_base).truncate().min_w(0.0).grow(1.0).key("text"))
                    .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_grep_open(n, tx));
                rows.push(r);
            }
        }
    }
    let status = g.status();
    let colour = if g.error.is_some() { c.danger.fg } else { c.text_muted };
    let cut = g.found.as_ref().filter(|f| f.truncated).map(|f| super::caveat::mark(k, super::caveat::KEY_GREP, super::caveat::grep(f.matches.len())));
    let status = row().key("grep-status").w_full().px(layout::dialog::PAD).py(space::SM).gap(space::SM).items_center().child(text(status).font(k.ty.small).color(colour).wrap().grow(1.0).min_w(0.0).key("grep-status-text")).children(cut);
    let list = col().key("grep-list").w_full().px(space::XS).pb(space::XS).max_h(340.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(rows);
    let foot = col().key("grep-foot").w_full().child(el().key("rule").w_full().h(space::HAIR).fill(c.border_weak).a11y_hidden()).child(keys_line(k, "grep-keys", "Enter searches, then opens the highlighted result \u{b7} ctrl-n ctrl-p or the arrows move \u{b7} Escape closes"));
    let input_row = row().key("grep-input-row").w_full().px(space::MD).pb(space::XS).child(input.w_full());
    dialog("change-grep", "Search the repository", 760.0).fit().child(fence::fenced([input_row, status], list, Some(foot))).build(k, layer);
}

/// A figure of the summary: a number over what it counts.
fn figure(k: &Kit, key: &'static str, n: u32, what: &'static str) -> El {
    let c = &k.c;
    col()
        .key(key)
        .grow(1.0)
        .gap(space::XS)
        .px(space::MD)
        .py(space::SM)
        .radius(k.radius.md)
        .fill(c.layer_02)
        .child(text(n.to_string()).font(k.ty.body_medium).color(c.text_base).single_line().key("n"))
        .child(text(what).font(k.ty.small).color(c.text_muted).single_line().key("what"))
}

/// A summary tile's words for its count, in the words every figure of the view has: a hunk is *viewed* (marked, by hand), *seen, not viewed* (some of its
/// changed lines were in view long enough, by themselves) or *not seen*. "Hunk" for exactly one hunk, "Hunks" for any other count.
pub(super) fn summary_hunk_label(standing: Standing, n: u32) -> &'static str {
    match (standing, n == 1) {
        (Standing::Viewed, true) => "Hunk viewed",
        (Standing::Viewed, false) => "Hunks viewed",
        (Standing::Seen, true) => "Hunk seen, not viewed",
        (Standing::Seen, false) => "Hunks seen, not viewed",
        (Standing::NotSeen, true) => "Hunk not seen",
        (Standing::NotSeen, false) => "Hunks not seen",
    }
}

/// The summary's "Look closely" section: the steps the walkthrough asked for a close look at, the ones not done yet first, each with where its
/// lines are and why; the count says how many are done, which is a manual arrival at the step that stayed for the dwell, or the hunk marked, and neither
/// auto-play nor scrolling past in Review. A press on a step goes to its lines in Review. `None` when the walkthrough has no such steps.
fn look_section(k: &Kit, looks: &[LookEntry], active: Option<usize>) -> Option<El> {
    let c = &k.c;
    if looks.is_empty() {
        return None;
    }
    let read = looks.iter().filter(|l| l.done).count();
    let count = format!("{read} of {} look-closely {} done", looks.len(), if looks.len() == 1 { "step" } else { "steps" });
    let head = row()
        .key("look-head")
        .w_full()
        .px(space::MD)
        .pt(space::SM)
        .gap(space::SM)
        .items_center()
        .child(text("Look closely").font(layout::ty::group_label(k)).color(c.text_faint).single_line().key("look-title"))
        .child(text(count).font(k.ty.small).color(c.text_muted).single_line().key("look-count"));
    let rows: Vec<El> = looks
        .iter()
        .enumerate()
        .map(|(pos, l)| {
            let n = l.step;
            let mark = if l.done { step_mark(k, Check::Done, None) } else { step_mark(k, Check::Open, None).help("Not done yet") };
            let words = col()
                .key("words")
                .grow(1.0)
                .min_w(0.0)
                .child(text(l.title.clone()).font(k.ty.small).color(c.text_base).truncate().key("title"))
                .child(text(l.reason.clone()).font(k.ty.small).color(c.text_muted).truncate().key("reason"));
            let state = if l.done { "done" } else { "not done yet" };
            let here = active == Some(pos);
            row()
                .key(format!("look-row-{n}"))
                .w_full()
                .px(space::MD)
                .py(space::SM)
                .gap(space::SM)
                .items_center()
                .radius(k.radius.md)
                .fill(if here { c.layer_02 } else { Color::TRANSPARENT })
                .hover(c.hover)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(format!("{}, {}, {state}: {}", l.title, l.places.join(", "), l.reason))
                .help(l.reason.clone())
                .child(mark)
                .child(words)
                .child(text(if l.places.len() > 1 { format!("{} +{}", l.place, l.places.len() - 1) } else { l.place.clone() }).font(k.ty.small).color(c.text_faint).truncate_head().min_w(0.0).max_w(220.0).key("place"))
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_jump_step(n, tx))
        })
        .collect();
    Some(col().key("summary-look").w_full().px(space::XS).pb(space::SM).child(head).child(col().key("look-list").w_full().max_h(168.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(rows)))
}

fn summary(s: &Rundr, v: &ChangeView, k: &Kit, active: usize, layer: &mut Vec<El>) {
    let c = &k.c;
    let Some(summary) = v.summary() else { return };
    let f = summary.figures;
    let figures = row()
        .key("summary-figures")
        .w_full()
        .gap(space::SM)
        .child(figure(k, "reviewed", f.hunks_viewed, summary_hunk_label(Standing::Viewed, f.hunks_viewed)))
        .child(figure(k, "scrolled", f.hunks_seen, summary_hunk_label(Standing::Seen, f.hunks_seen)))
        .child(figure(k, "pending", f.hunks_unseen, summary_hunk_label(Standing::NotSeen, f.hunks_unseen)));
    let lines = text(format!("{} of {} {} viewed \u{b7} {} of {} {} seen \u{b7} {} {}", f.files_viewed, f.files_total, if f.files_total == 1 { "file" } else { "files" }, f.lines_seen, f.lines_total, if f.lines_total == 1 { "changed line" } else { "changed lines" }, f.notes, if f.notes == 1 { "note" } else { "notes" })).font(k.ty.ui).color(c.text_muted).key("summary-lines");
    // The notes themselves, under the figures: where each is and what it says (the notes list has the same, and presses to jump).
    let notes_here = v.listed_notes();
    let notes_section = (!notes_here.is_empty()).then(|| {
        let rows: Vec<El> = notes_here
            .iter()
            .enumerate()
            .filter_map(|(pos, n)| {
                let (anchor, body) = v.note_line(*n)?;
                let first = body.lines().next().unwrap_or_default().to_owned();
                Some(
                    row()
                        .key(format!("summary-note-{pos}"))
                        .w_full()
                        .gap(space::SM)
                        .items_center()
                        .h(layout::row::LIST)
                        .label(format!("{anchor}: {body}"))
                        .child(text(anchor).font(k.ty.small_medium).color(c.text_base).truncate_head().min_w(0.0).max_w(240.0).key("anchor"))
                        .child(text(first).font(k.ty.small).color(c.text_muted).truncate().min_w(0.0).grow(1.0).key("body")),
                )
            })
            .collect();
        col()
            .key("summary-notes")
            .w_full()
            .gap(space::XS)
            .child(text("Notes").font(layout::ty::group_label(k)).color(c.text_faint).key("summary-notes-head"))
            .child(col().key("summary-notes-list").w_full().max_h(110.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(rows))
    });
    let active = active.min((summary.looks.len() + summary.hunks.len()).saturating_sub(1));
    let hunk_active = active.checked_sub(summary.looks.len());
    let mut rows: Vec<El> = Vec::new();
    let mut last: Option<Standing> = None;
    for (n, h) in summary.hunks.iter().enumerate() {
        if last != Some(h.standing) {
            last = Some(h.standing);
            let name = match h.standing {
                Standing::Viewed => "Viewed",
                Standing::Seen => "Seen, not viewed",
                Standing::NotSeen => "Not seen",
            };
            rows.push(row().key(format!("summary-head-{n}")).w_full().px(space::MD).pt(space::SM).child(text(name).font(layout::ty::group_label(k)).color(c.text_faint)));
        }
        let (file, hunk) = (h.f, h.h);
        let name = h.path.rsplit('/').next().unwrap_or(&h.path).to_owned();
        let r = list_row(k, format!("summary-hunk-{n}"), Some(n) == hunk_active)
            .label(format!("{}: {}", h.path, h.title))
            .child(text(h.title.clone()).font(layout::ty::row_title(k, false)).color(c.text_base).truncate().min_w(0.0).grow(1.0).key("title"))
            .child(text(name).font(k.ty.small).color(c.text_faint).single_line().key("file"))
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_jump_hunk(file, hunk, tx));
        rows.push(r);
    }
    let list = keyed(col().key("summary-list").w_full().px(space::XS).max_h(240.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).children(rows));
    let export = Button::new("Export notes").variant(ButtonVariant::Contrast).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.change_export(tx)).build(k).key("export");
    // "Send review…", where sending is allowed (Settings): it opens a preview and sends nothing itself.
    let send = s.change_front().and_then(|id| super::sendview::button(s, k, id));
    let says = text("Writes notes.md in the session\u{2019}s folder and copies it").font(k.ty.small).color(c.text_faint).truncate().min_w(0.0).key("export-says");
    let footer = footer(k, "summary-footer", Some(says), send.into_iter().chain([export]), true);
    // A walkthrough carried from an earlier range says so here and in the export: how many of its excerpts no longer match.
    let stale = v.all_ref().walkthrough.as_ref().and_then(rundr_explain::lineage::stale_note).map(|words| text(words).font(k.ty.small).color(c.text_muted).key("summary-stale").wrap());
    // The change by kind: files, lines and lines seen of each, and the total (see `kinds`).
    let by_kind = v.breakdown();
    let kinds = (!by_kind.rows.is_empty()).then(|| col().key("summary-kinds").w_full().gap(space::XS).child(text("By kind").font(layout::ty::group_label(k)).color(c.text_faint).key("summary-kinds-head")).child(super::kinds::grid(&by_kind, k, "summary-kinds-grid")));
    let head = col().key("summary-head").w_full().px(layout::dialog::PAD).pb(space::MD).gap(space::MD).child(figures).child(lines).children(notes_section).children(stale).children(kinds);
    // Everything between the header and the footer scrolls as one where the window is short; the lists in it keep their own height on a tall one.
    let look = look_section(k, &summary.looks, (active < summary.looks.len()).then_some(active));
    let body = col().key("summary-body").w_full().scroll(ScrollSpec { stick_bottom: false }).child(head).children(look).child(list);
    dialog("change-summary", "Summary", layout::dialog::L).fit().child(fence::fenced([], body, Some(footer))).build(k, layer);
}

/// What a `j`/`k` in a panel's list scrolls to.
pub fn notes_row_key(pos: usize) -> String {
    format!("notes-row-{pos}")
}

/// What a `j`/`k` in the summary scrolls to: the row at `n` of the one cursor, which is over the look rows, then the hunks.
pub fn summary_row_key(n: usize, looks: &[LookEntry]) -> String {
    match looks.get(n) {
        Some(l) => format!("look-row-{}", l.step),
        None => format!("summary-hunk-{}", n - looks.len()),
    }
}
