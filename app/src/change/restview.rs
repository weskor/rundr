//! Drawing the rest of a walkthrough: "The rest" under the steps in the rail (a row per group, a group opens to its files), and, in the player,
//! the closing card the last step's "next" lands on. Kit tokens and components only; the rows have the step rows' shape, and a file has the
//! marks the file tree gives it (status letter, `+N −M`, tick). What they do is in [`super::rest`].

use super::layout::{self, ICON, control, space, ty};
use super::rest::{Marks, RailItem, rail_key};
use super::steps::Check;
use super::tree::Mark;
use super::stepstrip::{self, step_mark};
use super::view::{Look, PANEL_ROW_PAD, delta, path_el};
use super::{ChangeView, caveat};
use crate::settings::ChangeStyle;
use crate::state::Rundr;
use rune::{Cursor, El, TextStyle, Tx, col, el, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::Kit;
use rune_kit::shell::SidebarHeader;
use rune_theme_opencode::icons as ic;
use rundr_explain::coverage::Tick;
use rundr_explain::generator::rest::NOT_PLACED_TITLE;

/// A rail row of the rest: as tall as a step's, with the step rows' own padding and motion.
const ROW_H: f32 = layout::row::TWO_LINE;
/// How far a file's row is set in from its group's: the chevron's slot and its gap.
const INDENT: f32 = space::XXL;
/// A file's tick and status letter columns, the file tree's own.
const TICK_W: f32 = control::BOX;
const MARK_W: f32 = layout::icon::MARK;

fn files_word(n: usize) -> String {
    format!("{n} {}", if n == 1 { "file" } else { "files" })
}

/// The base of a pressable rail row: the step row's.
fn base(k: &Kit, selected: bool) -> El {
    let r = row()
        .w_full()
        .min_h(ROW_H)
        .px(space::SM)
        .py(space::XS)
        .gap(space::SM)
        .center_y()
        .radius(k.radius.md)
        .motion(k.motion.control)
        .hover_group()
        .focusable(false)
        .focus_selected(selected)
        .preserve_focus_on_press(true);
    let r = k.interactive(r);
    if selected { r.fill(k.c.pressed) } else { r }
}

/// A group's box in the 20 pt status slot: a check once every file of it that counts is ticked, an empty box that says how many are, nothing for a
/// group with nothing to read.
fn group_mark(v: &ChangeView, k: &Kit, g: usize) -> El {
    let c = &k.c;
    match v.group_figures(g) {
        Some((done, counted)) if done == counted => step_mark(k, Check::Done, None).help(format!("All {} viewed", files_word(counted))),
        Some((done, counted)) => el().key("open").size(control::BOX, control::BOX).radius(k.radius.sm).line(c.border_base).help(format!("{done} of {} viewed", files_word(counted))),
        None => el().key("none").size(control::BOX, control::BOX).a11y_hidden(),
    }
}

/// The mark of a group the generator filled with files the model did not place (the group `Not on the tour`, or one whose files are all
/// among those the generator appended), saying how many; none for any other group. The rail's row and the closing card carry it.
pub(super) fn appended_mark(v: &ChangeView, k: &Kit, g: usize) -> Option<El> {
    let group = v.rest().get(g)?;
    let appended = v.walkthrough.as_ref().and_then(|w| w.meta.appended_files.as_deref()).unwrap_or_default();
    let placed_by_nobody = group.title == NOT_PLACED_TITLE || (!group.files.is_empty() && group.files.iter().all(|f| appended.contains(f)));
    placed_by_nobody.then(|| caveat::mark(k, caveat::KEY_APPENDED, caveat::appended(group.files.len())))
}

/// A group of the rest in the rail: a chevron, its title and how many files it has, the box; the note is the tooltip.
fn group_row(v: &ChangeView, k: &Kit, g: usize) -> El {
    let c = &k.c;
    let group = &v.rest()[g];
    let open = v.rail.open.contains(&g);
    let focused = v.rail_here() == Some(RailItem::Group(g));
    let count = files_word(group.files.len());
    let chevron = icon(if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT }, layout::icon::REGULAR).color(c.icon_base).key("chevron");
    let lead = row().key("avatar").size(control::BOX, control::BOX).center().child(chevron).a11y_hidden();
    let title = text(group.title.clone()).key("label").font(TextStyle { weight: 500.0, ..k.ty.ui_compact }).color(c.text_muted).max_lines(2).w_full().a11y_hidden();
    let subtitle = text(count.clone()).key("subtitle").font(k.ty.caption()).color(c.text_faint).truncate().w_full().a11y_hidden();
    let lines = col().key("lines").grow(1.0).shrink().min_w(0.0).child(title).child(subtitle);
    let status = row().key("status").size(control::SMALL, control::SMALL).center().child(group_mark(v, k, g));
    let r = base(k, focused)
        .label(format!("{}, {count}{}: {}", group.title, if open { ", open" } else { "" }, group.note))
        .child(lead)
        .child(lines)
        .children(appended_mark(v, k, g))
        .child(status)
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_rest_toggle(g, tx))
        .role("listitem")
        .key(rail_key(RailItem::Group(g)))
        .help(group.note.clone());
    if focused { r.child(el().key("rail-cursor").absolute(0.0, 0.0).w(space::NUDGE).h_full().fill(c.border_focus).a11y_hidden()) } else { r }
}

/// The colour of a file's status letter, the file tree's own: added and deleted have their own tokens, a modified file is quiet (warning yellow is
/// for caveat marks and "Updated" only), renamed has the info hue.
pub(super) fn mark_colour(l: &Look, m: Mark) -> rune::Color {
    match m {
        Mark::Added => l.add.count,
        Mark::Deleted => l.del.count,
        Mark::Modified => l.muted,
        Mark::Renamed | Mark::TypeChanged => l.info,
    }
}

/// What follows a file's name, as the file tree shows it: `+N −M` (at half strength for a file outside the totals), the tick (a check once viewed,
/// the "Changed" letter when it was and has been pushed to since) and the status letter, each in a column of its own.
fn marks_tail(l: &Look, m: Option<&Marks>) -> El {
    let mut tail = row().key("marks").items_center().gap(space::SM).a11y_hidden();
    let Some(m) = m else { return tail };
    if let Some(d) = delta(l, m.added as usize, m.removed as usize) {
        tail = tail.child(if m.dimmed { d.opacity(0.55) } else { d });
    }
    let mut tick = row().key("tick").w(TICK_W).items_center().justify_end();
    match m.tick {
        Some(Tick::Viewed) => tick = tick.help("Viewed").child(icon(l.check, ICON).color(l.read).key("tree-read")),
        Some(Tick::Changed) => {
            let letter = row().key("changed").size(control::BOX, control::BOX).center().radius(l.radius.xs).fill(l.warn_fill).edge(l.warn_border).help("Updated: pushed to since you viewed it");
            tick = tick.child(letter.child(text("U").font(l.badge).color(l.warn).a11y_hidden()));
        }
        None => {}
    }
    let letter = row().key("letter").w(MARK_W).items_center().justify_end().help(m.mark.word()).child(text(m.mark.letter()).font(l.small).color(mark_colour(l, m.mark)).key("status-letter"));
    tail.child(tick).child(letter)
}

/// A file of an open group in the rail: its icon and name, then its marks. Pressing it, or `Enter` with the cursor on it, goes to its header in Review.
fn file_row(v: &ChangeView, k: &Kit, l: &Look, g: usize, i: usize) -> El {
    let c = &k.c;
    let path = &v.rest()[g].files[i];
    let marks = v.rest_marks(path);
    let focused = v.rail_here() == Some(RailItem::File(g, i));
    let dim = marks.as_ref().is_none_or(|m| m.dimmed);
    let (dir, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, n)| (&path[..d.len() + 1], n));
    let glyph = crate::icons::badge(path, layout::icon::SMALL, if dim { c.icon_faint } else { c.icon_base }).key("file-icon").a11y_hidden();
    let mut words = row().key("path").items_center().min_w(0.0).shrink().grow(1.0).child(text(dir.to_owned()).font(k.ty.small).color(c.text_faint).truncate_head().min_w(0.0).shrink().key("dir"));
    words = words.child(text(name.to_owned()).font(TextStyle { weight: 500.0, ..k.ty.small }).color(if dim { c.text_faint } else { c.text_muted }).single_line().key("name"));
    let said = match &marks {
        Some(m) => format!("{path}, {}", m.mark.word()),
        None => format!("{path}, not in this diff"),
    };
    let r = base(k, focused)
        .min_h(layout::row::LIST)
        .pl(INDENT)
        .py(0.0)
        .child(glyph)
        .child(words)
        .child(marks_tail(l, marks.as_ref()))
        .label(said)
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_rest_file(g, i, tx))
        .role("listitem")
        .key(rail_key(RailItem::File(g, i)))
        .help(path.clone());
    if focused { r.child(el().key("rail-cursor").absolute(0.0, 0.0).w(space::NUDGE).h_full().fill(c.border_focus).a11y_hidden()) } else { r }
}

/// "The rest" under the steps of the rail: a row per group, with the files of the groups that are open under them. `None` where the walkthrough
/// has no rest.
pub(super) fn rail_section(v: &ChangeView, k: &Kit) -> Option<El> {
    let groups = v.rest();
    if groups.is_empty() {
        return None;
    }
    let l = Look::new(k, ChangeStyle::Fill);
    let mut rows: Vec<El> = Vec::new();
    for (g, group) in groups.iter().enumerate() {
        rows.push(group_row(v, k, g));
        if v.rail.open.contains(&g) {
            rows.extend((0..group.files.len()).map(|i| file_row(v, k, &l, g, i)));
        }
    }
    // The same section as the steps' (`stepstrip::rail_with`): the heading on the card's glyph line, the rows with no gap between them.
    let heading = SidebarHeader::new("The rest").count(groups.len()).build(k).pl(PANEL_ROW_PAD);
    Some(col().key("rest").role("group").label("The rest").w_full().motion(k.motion.disclosure).child(heading).children(rows))
}

// ---- the closing card --------------------------------------------------------------------------------------------------------------

/// The strip above the closing card, in the shape of the steps' own ("Step n of m", the previous and next step arrows and the title), with the Read | Play
/// control. Where the Change card is too narrow for the rail, "After step n" is the button of the steps' dropdown. Previous goes back to the last step; there
/// is no next.
pub(super) fn strip(s: &Rundr, v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let folded = super::read::rail_folded(v.tree.card_w);
    let line = row()
        .key("step-line")
        .w_full()
        .h(stepstrip::STRIP_LINE_H)
        .px(space::INSET)
        .gap(space::SM)
        .center_y()
        .child(stepstrip::step_count(v, k, format!("After step {}", v.steps().len()), folded))
        .children(stepstrip::step_arrows(s, k, ["walk-prev", "walk-next"], false, true))
        .child(text("The rest").font(ty::view_title(k)).color(c.text_base).truncate().key("step-title").min_w(0.0).grow(1.0))
        .child(super::readview::layout_control(k, crate::settings::WalkLayout::Play));
    col().key("step-strip").w_full().child(line).child(el().key("rule").w_full().h(space::HAIR).fill(c.border_muted).a11y_hidden())
}

/// A file of the card: its path (directory dim, name strong) and its marks, a press target that goes to its header in Review.
fn card_file(v: &ChangeView, k: &Kit, l: &Look, g: usize, i: usize) -> El {
    let c = &k.c;
    let path = &v.rest()[g].files[i];
    let marks = v.rest_marks(path);
    let dim = marks.as_ref().is_none_or(|m| m.dimmed);
    let glyph = crate::icons::badge(path, ICON, if dim { c.icon_faint } else { c.icon_base }).key("file-icon").a11y_hidden();
    let said = if marks.is_some() { path.clone() } else { format!("{path}, not in this diff") };
    row()
        .key(format!("rest-card-file-{g}-{i}"))
        .w_full()
        .h(layout::row::LIST)
        .px(space::SM)
        .gap(space::SM)
        .items_center()
        .radius(k.radius.md)
        .hover(l.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said)
        .child(glyph)
        .child(row().key("cell").grow(1.0).min_w(0.0).items_center().child(path_el(l, path)))
        .child(marks_tail(l, marks.as_ref()))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_rest_file(g, i, tx))
}

/// The closing card: after the last step, the groups of the rest, each with the note that says why it needs no close reading and its files; no
/// narration and no diagram. A file opens in Review.
pub(super) fn card(v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let l = Look::new(k, ChangeStyle::Fill);
    let groups = v.rest();
    let files: usize = groups.iter().map(|g| g.files.len()).sum();
    let mut body = col().key("rest-card").w_full().max_w(640.0).px(space::XL).py(space::XL).gap(space::LG);
    body = body
        .child(text("The rest").font(ty::page_title(k)).color(c.text_base).key("title"))
        .child(text(format!("{} in {} need no close reading. Press a file to open it in Review.", files_word(files), if groups.len() == 1 { "1 group".to_owned() } else { format!("{} groups", groups.len()) })).font(k.ty.ui).color(c.text_muted).wrap().key("lead"));
    for (g, group) in groups.iter().enumerate() {
        let count = files_word(group.files.len());
        let head = row()
            .key(format!("rest-card-{g}"))
            .w_full()
            .items_center()
            .gap(space::SM)
            .child(text(group.title.clone()).font(ty::section_heading(k)).color(c.text_base).truncate().min_w(0.0).shrink().key("title"))
            .child(text(count).font(k.ty.small).color(c.text_faint).single_line().key("count"))
            .children(appended_mark(v, k, g))
            .child(row().key("space").grow(1.0).a11y_hidden())
            .child(row().key("status").size(control::SMALL, control::SMALL).center().child(group_mark(v, k, g)));
        let mut section = col().key(format!("rest-card-group-{g}")).w_full().gap(space::XS).child(head).child(text(group.note.clone()).font(k.ty.ui).color(c.text_muted).wrap().key("note"));
        let mut list = col().key("files").w_full().pt(space::XS).role("list").label(format!("Files of {}", group.title));
        for i in 0..group.files.len() {
            list = list.child(card_file(v, k, &l, g, i));
        }
        section = section.child(list);
        body = body.child(section);
    }
    crate::scrolls::area(crate::theme::pal(k.dark), "walk-rest", crate::scrolls::Cue::Body, col().w_full().grow(1.0).min_h(0.0).fill(c.bg_base), col().w_full().items_center().child(body))
}
