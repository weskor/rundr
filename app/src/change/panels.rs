//! What the Change view puts over or among its rows besides code: the composer and the saved notes (rows among the lines), the notes list and the closing
//! summary (dialogs of OpenCode's presets, `next::dialog`; the repository search is the `next` view's `next::grep`), the file picker (the kit's `Combobox`) and
//! the header of an open file buffer. The state and the rules are `note`, `layers` and `files`; this is how they look.

use super::files::Files;
use super::layers::Panel;
use super::layout::{self, GAP, ICON, TEXT_PAD, TRAIL, space};
use super::next::dialog::{self, Spec, cancel, primary};
use super::next::dialogs::window;
use super::steps::Check;
use super::stepstrip::step_mark;
use super::view::{COMPOSE_INPUT, Look, cursor_mark, pinned};
use super::{ChangeView, note::Target};
use crate::state::Rundr;
use crate::views;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::popover::{self, HEADER, LIST};
use opencode_ui::style::{H2, UI, UI_MED, UI_SMALL};
use rune::{Color, Cursor, El, Key, KeyEvent, Tx, col, el, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::{Button, ButtonVariant, Combobox, ControlSize, IconButton, IconButtonVariant, Kit, TextArea};
use rundr_explain::coverage::{LookEntry, Standing};
use rundr_explain::model::NoteScope;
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
    let mut card = col().key("note").grow(1.0).min_w(0.0).max_w(layout::CARD_MEASURE).gap(space::XS).px(space::MD).py(space::SM).radius(l.radius.md).fill(l.card).line(l.border);
    card = card.child(text(place).font(l.word).color(l.muted).key("place"));
    if let Some(origin) = &origin {
        card = card.child(text(origin.clone()).font(l.small).color(l.muted).key("commit"));
    }
    card = card.child(text(body.clone()).font(l.dir).color(l.text).wrap().key("body"));
    if let Some(words) = super::sendview::sent_words(&note, rundr_core::model::now_ms()) {
        card = card.child(text(words).font(l.small).color(l.faint).key("sent"));
    }
    if let Some(words) = super::tellnotes::told_words(&note, rundr_core::model::now_ms()) {
        card = card.child(text(words).font(l.small).color(l.faint).key("told"));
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
    let kind = crate::icons::badge(&buffer.path, ICON, l.icon).key("file-icon").a11y_hidden();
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

/// The panel in front, as a dialog of OpenCode's presets (`next::dialog`): the notes list and the summary are drawn here, the repository search is the `next` view's
/// own (one dialog for both views, `next::grep`). Each is Large (680 wide, at most 600 and never more than the window less 64 high; a drawer in a narrow window),
/// its title 15/530, its body scrolling between the title and a footer of ghost buttons and the one filled button.
pub(super) fn build(s: &Rundr, v: &ChangeView, layer: &mut Vec<El>) {
    let p = super::next::pal(s);
    match v.panel {
        Panel::None => {}
        Panel::Notes { active } => layer.extend(notes_list(s, v, p, active)),
        Panel::Grep => super::next::grep::dialog(s, v, p, layer),
        Panel::Summary { active } => layer.extend(summary(s, v, p, active)),
    }
}

/// A list the panel's keys act on. It takes the keyboard when the panel opens (`layers` puts it there) and hands every key to the view, whose keys `j`, `k`,
/// `Enter`, `e` and `d d` they are; Tab it leaves to the focus order.
pub(super) fn keyed(list: El) -> El {
    list.role("list").focusable(true).on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.change_key(ev, tx))
}

/// One row of a panel's list: `active` is the one the keys are on.
pub(super) fn list_row(k: &Kit, key: String, active: bool) -> El {
    row().key(key).w_full().min_h(layout::row::LIST).px(space::MD).gap(space::SM).items_center().radius(k.radius.md).fill(if active { k.c.layer_02 } else { Color::TRANSPARENT }).hover(k.c.hover).cursor(Cursor::Pointer).role("button")
}

/// A row of a list inside a dialog, in OpenCode's list look: 6 pt corners, `row_active` where the keys are and under the pointer, 8 pt in, a press chooses it.
fn pick_row(nk: &Kit, p: &Pal, key: String, active: bool) -> El {
    row()
        .key(key)
        .w_full()
        .px(LIST.pad_l)
        .gap(space::SM)
        .center_y()
        .radius(nk.radius.md)
        .fill(if active { p.row_active } else { Color::TRANSPARENT })
        .hover(p.row_active)
        .press(p.pressed)
        .cursor(Cursor::Pointer)
        .role("button")
}

/// The notes of the change as a dialog: how many, one row for each (where it is, what it says, and the tags that say where it is not what it was), the keys that act
/// on them as the footer's caption, and the actions on the notes (`Send review…` where sending is allowed, `Close`, the one filled `Export notes`). With no note the
/// list says how to write one and there is nothing to export.
fn notes_list(s: &Rundr, v: &ChangeView, p: &'static Pal, active: usize) -> Vec<El> {
    let nk = kit(p);
    let listed = v.listed_notes();
    let active = active.min(listed.len().saturating_sub(1));
    let mut rows: Vec<El> = Vec::new();
    for (pos, n) in listed.iter().copied().enumerate() {
        let Some((anchor, body)) = v.note_line(n) else { continue };
        let here = pos == active;
        let mut head = row().key("note-head").w_full().gap(space::SM).center_y().child(text(anchor.clone()).font(UI_MED).color(p.text).truncate_head().key("anchor").min_w(0.0));
        let unanchored = v.note_unanchored(n);
        if unanchored {
            // Its hunk is not in the diff any more: the note is kept, and says where it was.
            head = head.child(text("unanchored").font(UI_SMALL).color(p.muted).single_line().key("unanchored"));
        }
        // Written in a commit's view: on its line here when it has one, else listed under its commit.
        let origin = v.note_origin(n);
        if let Some(origin) = &origin {
            head = head.child(text(origin.clone()).font(UI_SMALL).color(p.muted).single_line().key("commit"));
        }
        if let Some(words) = v.notes.get(n).and_then(|note| super::sendview::sent_words(&note, rundr_core::model::now_ms())) {
            head = head.child(text(words).font(UI_SMALL).color(p.muted).single_line().key("sent"));
        }
        if let Some(words) = v.notes.get(n).and_then(|note| super::tellnotes::told_words(&note, rundr_core::model::now_ms())) {
            head = head.child(text(words).font(UI_SMALL).color(p.muted).single_line().key("told"));
        }
        let words = col().key("words").grow(1.0).min_w(0.0).child(head).child(text(body.clone()).font(UI.lh(20.0)).color(p.muted).wrap().key("body"));
        let label = format!("{anchor}{}{}: {body}", if unanchored { " (unanchored)" } else { "" }, origin.as_ref().map_or(String::new(), |o| format!(" ({o})")));
        rows.push(pick_row(nk, p, format!("notes-row-{pos}"), here).min_h(LIST.row_h).py(space::XS).items_start().label(label).child(words).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
            if let Some(id) = s.change_front().map(str::to_owned) {
                s.change_jump_note(&id, n, tx);
            }
        }));
    }
    let count = listed.len();
    let title = if count == 1 { "1 note".to_owned() } else { format!("{count} notes") };
    let body = if rows.is_empty() {
        col().key("notes-empty").w_full().child(text("No notes yet. Press c on a line to write one.").font(UI.lh(20.0)).color(p.muted).wrap())
    } else {
        keyed(col().key("notes-list").w_full().gap(LIST.row_gap).children(rows))
    };
    let mut spec = Spec::new("change-notes", "Notes", DialogSize::Large, Rundr::change_panel_close)
        .own_keys()
        .pinned(row().key("notes-count").w_full().child(text(title).font(UI_SMALL.lh(16.0)).color(p.muted).single_line()))
        .body(body);
    // The keys are for the notes: with none there is nothing to move over, jump to, edit or delete.
    if count > 0 {
        spec = spec.lead(text("j k move \u{b7} Enter jumps to the note \u{b7} e edits \u{b7} d d deletes").font(UI_SMALL.lh(16.0)).color(p.muted).wrap().shrink().min_w(0.0).key("notes-keys"));
    }
    // The actions on the notes, as the summary has them. With no note there is nothing to send or export.
    if count > 0
        && let Some(send) = s.change_front().and_then(|id| super::next::summary::send_button(s, nk, p, id))
    {
        spec = spec.button(send);
    }
    if count > 0 {
        spec = spec.button(super::next::tell::button(p));
    }
    spec = spec.button(cancel(p, "notes-close", "Close", Rundr::change_panel_close));
    if count > 0 {
        spec = spec.button(primary(p, "export", "Export notes", |s: &mut Rundr, tx: &mut Tx| s.change_export(tx)));
    }
    dialog::layer(s, p, window(s), spec)
}

/// A figure of the summary: a number over what it counts, on a card of `layer2`.
fn figure(nk: &Kit, p: &Pal, key: &'static str, n: u32, what: &'static str) -> El {
    col()
        .key(key)
        .grow(1.0)
        .gap(space::XS)
        .px(space::MD)
        .py(space::SM)
        .radius(nk.radius.md)
        .fill(p.layer2)
        .child(text(n.to_string()).font(H2).color(p.text).single_line().key("n"))
        .child(text(what).font(UI_SMALL.lh(16.0)).color(p.muted).single_line().key("what"))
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
fn look_section(nk: &Kit, p: &Pal, looks: &[LookEntry], active: Option<usize>) -> Option<El> {
    if looks.is_empty() {
        return None;
    }
    let read = looks.iter().filter(|l| l.done).count();
    let count = format!("{read} of {} look-closely {} done", looks.len(), if looks.len() == 1 { "step" } else { "steps" });
    let head = row()
        .key("look-head")
        .w_full()
        .px(LIST.pad_l)
        .gap(space::SM)
        .center_y()
        .child(text("Look closely").font(HEADER).color(p.muted).single_line().key("look-title"))
        .child(text(count).font(HEADER).color(p.muted).single_line().key("look-count"));
    let rows: Vec<El> = looks
        .iter()
        .enumerate()
        .map(|(pos, l)| {
            let n = l.step;
            let mark = if l.done { step_mark(nk, Check::Done, None) } else { step_mark(nk, Check::Open, None).help("Not done yet") };
            let words = col()
                .key("words")
                .grow(1.0)
                .min_w(0.0)
                .child(text(l.title.clone()).font(UI).color(p.text).truncate().key("title"))
                .child(text(l.reason.clone()).font(UI_SMALL.lh(16.0)).color(p.muted).truncate().key("reason"));
            let state = if l.done { "done" } else { "not done yet" };
            pick_row(nk, p, format!("look-row-{n}"), active == Some(pos))
                .min_h(layout::row::TWO_LINE)
                .py(space::XS)
                .label(format!("{}, {}, {state}: {}", l.title, l.places.join(", "), l.reason))
                .help(l.reason.clone())
                .child(mark)
                .child(words)
                .child(text(if l.places.len() > 1 { format!("{} +{}", l.place, l.places.len() - 1) } else { l.place.clone() }).font(UI_SMALL.lh(16.0)).color(p.muted).truncate_head().min_w(0.0).max_w(220.0).key("place"))
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_jump_step(n, tx))
        })
        .collect();
    Some(col().key("summary-look").w_full().gap(space::XS).child(head).child(crate::scrolls::area(p, "look-list", crate::scrolls::Cue::List, col().w_full().max_h(3.5 * layout::row::TWO_LINE).min_h(0.0), col().w_full().gap(LIST.row_gap).children(rows))))
}

/// The summary (`space e`): three figures (hunks viewed, seen and not seen), the files and lines in words, the notes, the change by kind, the steps to look at closely
/// and every hunk by how far it was read, in one body that scrolls between the title and the footer. `Send review…` (where sending is allowed) and `Close` are ghosts;
/// `Export notes` is the one filled button. The keys are the list of hunks' (`layers`).
fn summary(s: &Rundr, v: &ChangeView, p: &'static Pal, active: usize) -> Vec<El> {
    let nk = kit(p);
    let Some(summary) = v.summary() else { return Vec::new() };
    let f = summary.figures;
    let figures = row()
        .key("summary-figures")
        .w_full()
        .gap(space::SM)
        .child(figure(nk, p, "reviewed", f.hunks_viewed, summary_hunk_label(Standing::Viewed, f.hunks_viewed)))
        .child(figure(nk, p, "scrolled", f.hunks_seen, summary_hunk_label(Standing::Seen, f.hunks_seen)))
        .child(figure(nk, p, "pending", f.hunks_unseen, summary_hunk_label(Standing::NotSeen, f.hunks_unseen)));
    // What was read, as progress rows (the one component every fraction is shown with): the files viewed and the changed lines seen, each of all that count.
    let share = |n: u32, of: u32| if of == 0 { 0.0 } else { n as f32 / of as f32 };
    // Side by side, so the dialog is no taller than the line of words it was.
    let lines = row()
        .key("summary-readings")
        .w_full()
        .gap(space::XL)
        .child(crate::progress_row::build(p, crate::progress_row::Progress::new("summary-files", "Files viewed", format!("{} of {}", f.files_viewed, f.files_total), share(f.files_viewed, f.files_total))).grow(1.0).min_w(0.0))
        .child(crate::progress_row::build(p, crate::progress_row::Progress::new("summary-lines", "Changed lines seen", format!("{} of {}", f.lines_seen, f.lines_total), share(f.lines_seen, f.lines_total))).grow(1.0).min_w(0.0));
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
                        .px(LIST.pad_l)
                        .gap(space::SM)
                        .center_y()
                        .h(LIST.row_h)
                        .label(format!("{anchor}: {body}"))
                        .child(text(anchor).font(UI_MED).color(p.text).truncate_head().min_w(0.0).max_w(240.0).key("anchor"))
                        .child(text(first).font(UI).color(p.muted).truncate().min_w(0.0).grow(1.0).key("body")),
                )
            })
            .collect();
        col()
            .key("summary-notes")
            .w_full()
            .child(popover::group_header(p, LIST, "summary-notes-head".to_owned(), "Notes", 0.0))
            .child(crate::scrolls::area(p, "summary-notes-list", crate::scrolls::Cue::List, col().w_full().max_h(3.5 * LIST.row_h).min_h(0.0), col().w_full().children(rows)))
    });
    let active = active.min((summary.looks.len() + summary.hunks.len()).saturating_sub(1));
    let hunk_active = active.checked_sub(summary.looks.len());
    let mut rows: Vec<El> = Vec::new();
    let mut last: Option<Standing> = None;
    for (n, h) in summary.hunks.iter().enumerate() {
        if last != Some(h.standing) {
            let name = match h.standing {
                Standing::Viewed => "Viewed",
                Standing::Seen => "Seen, not viewed",
                Standing::NotSeen => "Not seen",
            };
            rows.push(popover::group_header(p, LIST, format!("summary-head-{n}"), name, if last.is_some() { LIST.head } else { 0.0 }));
            last = Some(h.standing);
        }
        let (file, hunk) = (h.f, h.h);
        let name = h.path.rsplit('/').next().unwrap_or(&h.path).to_owned();
        rows.push(
            pick_row(nk, p, format!("summary-hunk-{n}"), Some(n) == hunk_active)
                .h(LIST.row_h)
                .label(format!("{}: {}", h.path, h.title))
                .child(text(h.title.clone()).font(UI).color(p.text).truncate().min_w(0.0).grow(1.0).key("title"))
                .child(text(name).font(UI_SMALL.lh(16.0)).color(p.muted).single_line().key("file"))
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_jump_hunk(file, hunk, tx)),
        );
    }
    let list = crate::scrolls::area(p, "summary-list", crate::scrolls::Cue::List, keyed(col().w_full().max_h(7.5 * LIST.row_h).min_h(0.0)), col().w_full().gap(LIST.row_gap).children(rows));
    // A walkthrough carried from an earlier range says so here and in the export: how many of its excerpts no longer match.
    let stale = v.all_ref().walkthrough.as_ref().and_then(rundr_explain::lineage::stale_note).map(|words| text(words).font(UI_SMALL.lh(18.0)).color(p.muted).key("summary-stale").wrap());
    // The change by kind: files, lines and lines seen of each, and the total (see `kinds`).
    let by_kind = v.breakdown();
    let kinds = (!by_kind.rows.is_empty()).then(|| {
        col().key("summary-kinds").w_full().child(popover::group_header(p, LIST, "summary-kinds-head".to_owned(), "By kind", 0.0)).child(super::kinds::grid(&by_kind, nk, "summary-kinds-grid").px(LIST.pad_l))
    });
    let look = look_section(nk, p, &summary.looks, (active < summary.looks.len()).then_some(active));
    let body = col().key("summary-body").w_full().gap(space::MD).child(figures).child(lines).children(notes_section).children(stale).children(kinds).children(look).child(list);
    let says = text("Writes notes.md in the session\u{2019}s folder and copies it").font(UI_SMALL.lh(16.0)).color(p.muted).truncate().min_w(0.0).key("export-says");
    let mut spec = Spec::new("change-summary", "Summary", DialogSize::Large, Rundr::change_panel_close).own_keys().body(body).lead(says);
    // "Send review…", where sending is allowed (Settings): it opens a preview and sends nothing itself.
    if let Some(send) = s.change_front().and_then(|id| super::next::summary::send_button(s, nk, p, id)) {
        spec = spec.button(send);
    }
    if v.notes.count() > 0 {
        spec = spec.button(super::next::tell::button(p));
    }
    spec = spec.button(cancel(p, "summary-close", "Close", Rundr::change_panel_close)).button(primary(p, "export", "Export notes", |s: &mut Rundr, tx: &mut Tx| s.change_export(tx)));
    dialog::layer(s, p, window(s), spec)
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
