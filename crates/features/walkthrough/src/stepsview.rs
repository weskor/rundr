//! The steps of a walkthrough in OpenCode's language: a list like the file tree (240 wide, how many are done; rows of 28 with the number, the title, the file muted after it and the check or the eye at the right; "The rest" as groups in
//! the same rows), the `Step 4 of 4 ▾` button of the bar, which stands for it where there is no room for the list, the popover that button opens, and the one 32 pt
//! row a stale walkthrough puts at the top.

use rundr_ui::tokens::border::line_end;
use rundr_ui::tokens::ty;
use crate::prelude::*;
use rundr_ui::caveat;
use rundr_change::rest::{RailItem, rail_key};
use rundr_change::steps::Check;
use super::{stale};
use rundr_ui::buttons::{leaves_keys, member};
use rundr_ui::layout::bar::{BAR_PAD, ROW_H};
use rundr_ui::buttons::{CONTROL_H, icon_button};
use rundr_settings::WalkLayout;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{INSTANT, UI, UI_MED, UI_SMALL};
use opencode_ui::popup::Align;
use rune::{Color, El, Tx, col, el, icon, row, text};

use rune_theme_opencode::{icons as ic, tree_icons};

/// The list's width: the tree's.
pub const LIST_W: f32 = rundr_change::layout::TREE_W;
/// The walkthrough's list gives way to the button in the header under this card width (STUDY 4.5).
pub const FOLDS_BELOW: f32 = 900.0;

const NUMBER: rune::TextStyle = ty::UI_SMALL_TNUM;
const SMALL: rune::TextStyle = ty::SMALL;

/// Whether the steps are a list beside the page: the card is laid out and is wide enough (before the first layout it is not known, so wide).
pub fn list_shown<V: WalkViews>(v: &Change<V>) -> bool {
    v.browse.tree.card_w <= 0.0 || v.browse.tree.card_w >= FOLDS_BELOW
}

// ---- the pair and the arrows ---------------------------------------------------------------------------------------------------

/// One half of the Read | Play pair, in the mode switch's anatomy (`rundr_ui::view_bar`): a 28 pt tab with its words, 10 pt of padding, the half that is on in `layer2` and the medium weight.
fn half<H: WalkHost>(p: &Pal, key: &'static str, label: &'static str, tip: &str, on: bool, to: &'static str) -> El {
    let b = row()
        .key(key)
        .h(CONTROL_H)
        .px(10.0)
        .center_y()
        .radius(rundr_ui::tokens::radius::CONTROL)
        .fill(if on { p.layer2 } else { Color::TRANSPARENT })
        .hover(if on { p.layer2 } else { p.hover })
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("tab")
        .label(label)
        .help(tip.to_owned())
        .focus_selected(on)
        .child(text(label).font(if on { UI_MED } else { UI }).color(if on { p.text } else { p.muted }).single_line());
    member(rundr_ui::widgets::help_keys(b, ["space", "p"]), p).on_press_tx(move |s: &mut H, tx: &mut Tx| {
        s.run("change.walk", serde_json::json!({ "to": to }), tx);
        tx.blur();
    })
}

/// What the pair takes: both tabs at the medium weight, so the width does not move with the one that is on.
pub fn pair_w() -> f32 {
    2.0 * 20.0 + measure("Read", UI_MED) + measure("Play", UI_MED) + 4.0
}

/// What the one button takes where the bar has no room for the pair.
pub fn toggle_w() -> f32 {
    20.0 + measure("Read", UI_MED).max(measure("Play", UI_MED))
}

/// Read | Play: the layout of Walkthrough mode, two tabs in words. The layouts are named as the palette names them; neither is drawn as a play triangle, which is the transport's.
pub fn layout_pair<H: WalkHost>(s: &H, p: &Pal, now: WalkLayout) -> El {
    let _ = s;
    // The two tabs are members of the bar's roving toolbar (`change::header`): one Tab stop for the bar's right side, ← and → between them.
    row()
        .key("walk-layout")
        .gap(4.0)
        .center_y()
        .role("tablist")
        .label("Layout")
        .child(half::<H>(p, "layout-read", "Read", "A page per step", now == WalkLayout::Read, "layout-read"))
        .child(half::<H>(p, "layout-play", "Play", "The narration with the diagram and the code", now == WalkLayout::Play, "layout-play"))
}

/// Read | Play as one button, where the bar has no room for the pair: the layout that is on, in words; a press switches to the other.
pub fn layout_toggle<H: WalkHost>(s: &H, p: &Pal, now: WalkLayout) -> El {
    let _ = s;
    let (word, to, tip) = match now {
        WalkLayout::Read => ("Read", "layout-play", "Switch to Play: the narration with the diagram and the code"),
        _ => ("Play", "layout-read", "Switch to Read: a page per step"),
    };
    let b = row()
        .key("walk-layout")
        .h(CONTROL_H)
        .px(10.0)
        .center_y()
        .radius(rundr_ui::tokens::radius::CONTROL)
        .fill(p.layer2)
        .hover(p.layer2)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(format!("{word} layout. Switch to the other"))
.help(tip)
        .child(text(word).font(UI_MED).color(p.text).single_line());
    member(rundr_ui::widgets::help_keys(b, ["space", "p"]), p).on_press_tx(move |s: &mut H, tx: &mut Tx| {
        s.run("change.walk", serde_json::json!({ "to": to }), tx);
        tx.blur();
    })
}

/// The previous and next step arrows, 28 wide: `keys` are their element keys.
pub fn arrows<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal, keys: [&'static str; 2]) -> El {
    let closing = v.lesson.walk.closing;
    let first = v.lesson.walk.previous_live().is_none() && !closing;
    let last = closing || (v.lesson.walk.next_live().is_none() && v.rest().is_empty());
    let one = |glyph: &'static rune::Icon, key: &'static str, label: &'static str, to: &'static str, off: bool| {
        let b = member(icon_button(p, key, glyph, label, 28.0, false), p);
        let b = if off {
            b.opacity(0.4).inert()
        } else {
            b.on_press_tx(move |s: &mut H, tx: &mut Tx| {
                s.run("change.walk", serde_json::json!({ "to": to }), tx);
                tx.blur();
            })
        };
        rundr_settings::keys::tip_keys(s.keymap(), b, label, Some(if to == "next" { "change.walk:next" } else { "change.walk:previous" }))
    };
    row().key("step-arrows").center_y().child(one(&ic::CHEVRON_LEFT, keys[0], "Previous step", "previous", first)).child(one(&ic::CHEVRON_RIGHT, keys[1], "Next step", "next", last))
}

// ---- the list ------------------------------------------------------------------------------------------------------------------------

/// What the list says is done, as the row under its header: `4 steps`, `2 done` and the bar. The bar's own position (`Step 2 of 4`) is the bar's; a step is done once its page was reached and stayed on.
fn progress<V: WalkViews>(v: &Change<V>, p: &Pal) -> El {
    let count = v.step_count();
    let share = if count.counted == 0 { 0.0 } else { count.done as f32 / count.counted as f32 };
    let row = rundr_ui::progress_row::Progress::new("steps-progress", count.steps_words(), count.done_words(), share).detail(count.outdated_words());
    rundr_ui::progress_row::build(p, row).px(BAR_PAD).py(8.0).help("A step is done once you reached its page yourself and stayed on it for a moment")
}

/// `1 file`, `2 files`.
fn files_word(n: usize) -> String {
    format!("{n} {}", if n == 1 { "file" } else { "files" })
}

/// The width of a row's content: the list less the padding of its column and of the row.
const ROW_INNER: f32 = LIST_W - 2.0 * 8.0 - 2.0 * 8.0;
/// The number's column, the gap between a row's children, and the width of a trailing mark (the eye, the check).
const NUMBER_W: f32 = 16.0;
const GAP: f32 = 6.0;
const TRAILING_W: f32 = 14.0;
/// The least a file name is shown in: under this it is left out, since an ellipsis alone says nothing.
const FILE_MIN: f32 = 40.0;

fn measure(words: &str, style: rune::TextStyle) -> f32 {
    rune::text::measure(words, &[], style, None).0
}

/// How a step row's `room` is shared by the title and the file name: both whole where they fit; else the title keeps what it needs (all of the room if
/// it needs more) and the file name is cut to what is left, with an ellipsis, or is left out (none) where that is under [`FILE_MIN`].
pub fn share(title: f32, file: f32, room: f32) -> (f32, Option<f32>) {
    if title + file <= room {
        return (title, Some(file));
    }
    let title_w = title.min(room);
    let left = room - title_w;
    (title_w, (left >= FILE_MIN).then_some(left))
}

/// The number, title and file of a step's row, and what is at its right.
fn step_row<H: WalkHost>(v: &CV<H>, p: &Pal, n: usize, current: bool) -> El {
    let step = &v.steps()[n];
    let check = v.check_of(n);
    let outdated = check == Check::Outdated;
    let file = {
        let first = step.excerpts().next().map(|e| e.path.rsplit('/').next().unwrap_or(e.path).to_owned()).unwrap_or_else(|| step.path.rsplit('/').next().unwrap_or(&step.path).to_owned());
        let more = step.excerpt_count().saturating_sub(1);
        if more > 0 { format!("{first} +{more}") } else { first }
    };
    let ink = p.text;
    let font = if current { UI_MED } else { UI };
    let file_words = file.clone();
    // The title has the room first: the file name is what is cut, with an ellipsis, or left out where there is none to spare.
    // The mark of an outdated step takes the eye's place.
    let look = v.look_of(n).filter(|_| check != Check::Done && !outdated);
    let trailing = usize::from(look.is_some()) + usize::from(check == Check::Done);
    let mark_w = if outdated { measure("outdated", UI_SMALL) + GAP } else { 0.0 };
    let room = ROW_INNER - NUMBER_W - GAP * (3 + trailing) as f32 - TRAILING_W * trailing as f32 - mark_w - 1.0;
    let (title_natural, file_natural) = (measure(&step.title, font), measure(&file_words, UI));
    let (title_w, file_w) = share(title_natural, file_natural, room);
    let mut title = text(step.title.clone()).key("label").font(font).color(ink).truncate_fade().min_w(0.0).shrink().a11y_hidden();
    if title_w < title_natural {
        title = title.max_w(title_w);
    }
    // The file's name is shown whole or not at all: a name cut mid-word at the row's end reads as a mistake.
    let file_w = file_w.filter(|w| *w >= file_natural);
    let file_el = file_w.map(|w| {
        let words = text(file_words).key("file").font(UI).color(p.muted).truncate_fade().min_w(0.0).shrink().a11y_hidden();
        if w < file_natural { words.max_w(w) } else { words }
    });
    let mut r = row()
        .key(rundr_change::ids::step_key(n))
        .w_full()
        .h(ROW_H)
        .pl(8.0)
        .pr(8.0)
        .gap(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(if current { p.pressed } else { Color::TRANSPARENT })
        .hover(if current { p.pressed } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        .role("listitem")
        .focus_selected(current)
        .label(format!(
            "Step {}: {}, {file}, {}{}",
            n + 1,
            step.title,
            match check {
                Check::Done => "done",
                Check::Open => "not done yet",
                Check::Context => "context only",
                Check::Outdated => "outdated",
            },
            v.look_of(n).map_or_else(String::new, |reason| format!(", look closely: {reason}"))
        ))
        // The path is the pointer's tooltip (`pointer_tip`): a screen reader hears it as the row's description.
        .description(step.path.clone())
        .child(rundr_ui::widgets::pointer_tip(&step.path, Some(rune::Side::Left)))
        .child(el().key("number").w(16.0).child(text((n + 1).to_string()).font(NUMBER).color(p.muted).single_line().a11y_hidden()))
        .child(title)
        .children(file_el);
    r = r.child(el().key("grow").grow(1.0).min_w(0.0).a11y_hidden());
    // The eye marks a step that asks for a close look and is not done yet: where most steps ask for it, a mark on every row sorts nothing.
    if let Some(reason) = look {
        r = r.child(el().key("look").size(14.0, 14.0).center().role("status").label(format!("Look closely: {reason}")).help(reason.to_owned()).child(icon(&ic::EYE, 14.0).color(p.icon_muted)));
    }
    if outdated {
        r = r.child(text("outdated").key("outdated").font(UI_SMALL).color(p.muted).single_line().help("Its files changed since the walkthrough was written"));
    }
    if check == Check::Done {
        r = r.child(el().key("done").size(14.0, 14.0).center().help("Done").child(icon(&ic::CHECK, 14.0).color(p.accent)));
    }
    member(r, p).on_press_tx(move |s: &mut H, tx: &mut Tx| {
        s.change_step(n, tx);
        tx.blur();
    })
}

/// A group of the rest: a chevron, its title, a check once the files that count are viewed, and its number of files, faint, at the right (the popover's row is the same).
fn group_row<H: WalkHost>(v: &CV<H>, p: &Pal, g: usize) -> El {
    let group = &v.rest()[g];
    let open = v.lesson.rail.open.contains(&g);
    let count = files_word(group.files.len());
    let mut r = row()
        .key(rail_key(RailItem::Group(g)))
        .w_full()
        .h(ROW_H)
        .px(8.0)
        .gap(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .hover(p.hover)
        .hover_motion(INSTANT, INSTANT)
        .role("listitem")
        .label(format!("{}, {count}{}: {}", group.title, if open { ", open" } else { "" }, group.note))
        .child(rundr_ui::widgets::pointer_tip(&format!("{count}: {}", group.note), Some(rune::Side::Left)))
        .child(icon(if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT }, 16.0).key("chevron").color(p.icon_muted))
        .child(text(group.title.clone()).key("label").font(UI).color(p.muted).truncate_fade().min_w(0.0).shrink())
        .children(v.appended_caveat(g).map(|what| caveat::mark(kit(p), rundr_change::caveat::KEY_APPENDED, what)))
        .child(el().key("grow").grow(1.0).min_w(0.0).a11y_hidden())
        .child(text(group.files.len().to_string()).key("count").font(NUMBER).color(p.muted).single_line());
    // Where any group has a check, the others keep its place, so the counts of every row end at the same edge.
    let reserve = (0..v.rest().len()).any(|i| v.group_figures(i).is_some());
    r = r.children(match v.group_figures(g) {
        Some((done, counted)) => Some({
            let all = done == counted;
            el().key(if all { "done" } else { "open" }).size(14.0, 14.0).center().help(if all { format!("All {counted} viewed") } else { format!("{done} of {counted} viewed") }).child(icon(&ic::CHECK, 14.0).color(if all { p.accent } else { p.icon_faint }).opacity(if all { 1.0 } else { 0.0 }))
        }),
        None => reserve.then(|| el().key("done-slot").size(14.0, 14.0).a11y_hidden()),
    });
    member(r, p).on_press_tx(move |s: &mut H, tx: &mut Tx| {
        s.change_rest_toggle(g, tx);
        tx.blur();
    })
}

/// A file of an open group: its badge and name, in the tree's anatomy; a press goes to its header in Review.
fn file_row<H: WalkHost>(v: &CV<H>, p: &Pal, g: usize, i: usize) -> El {
    let path = &v.rest()[g].files[i];
    let known = v.rest_marks(path).is_some();
    let (dir, name) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, n)| (&path[..d.len() + 1], n));
    let r = row()
        .key(rail_key(RailItem::File(g, i)))
        .w_full()
        .h(ROW_H)
        .pl(30.0)
        .pr(8.0)
        .gap(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .hover(p.hover)
        .hover_motion(INSTANT, INSTANT)
        .role("listitem")
        .label(if known { path.clone() } else { format!("{path}, not in this diff") })
        .child(rundr_ui::widgets::pointer_tip(path, Some(rune::Side::Left)))
        .child(icon(tree_icons::file(path).icon(), 16.0).key("file-icon").color(p.icon_muted))
        .child(text(dir.to_owned()).key("dir").font(UI).color(p.muted).truncate_head().min_w(0.0).shrink())
        .child(text(name.to_owned()).key("name").font(UI).color(p.muted).single_line());
    let r = if known { r } else { r.opacity(0.6) };
    member(r, p).on_press_tx(move |s: &mut H, tx: &mut Tx| {
        s.change_rest_file(g, i, tx);
        tx.blur();
    })
}

/// "The rest": a label row (a press is the page of the rest) over a row per group, and the files of the groups that are open.
fn rest_section<H: WalkHost>(v: &CV<H>, p: &Pal) -> Option<El> {
    let groups = v.rest();
    if groups.is_empty() {
        return None;
    }
    let on = v.lesson.walk.closing;
    let head = member(
        row()
            .key("rest")
            .w_full()
            .h(ROW_H)
            .px(8.0)
            .gap(6.0)
            .center_y().radius(rundr_ui::tokens::radius::CONTROL)
            .fill(if on { p.pressed } else { Color::TRANSPARENT })
            .hover(if on { p.pressed } else { p.hover })
            .hover_motion(INSTANT, INSTANT)
            .role("listitem")
            .focus_selected(on)
            .label("The rest: files that need no close reading")
            .help("The rest: files that need no close reading")
            .child(text("The rest").font(if on { UI_MED } else { UI_SMALL }).color(if on { p.text } else { p.muted }).single_line().key("rest-title"))
            .child(text(groups.len().to_string()).font(SMALL).color(p.muted).single_line().key("rest-count")),
        p,
    )
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        s.walk_rest_page(tx);
        tx.blur();
    });
    let mut section = col().key("rest-list").w_full().pt(8.0).gap(0.0).child(head);
    for (g, group) in groups.iter().enumerate() {
        section = section.child(group_row::<H>(v, p, g));
        if v.lesson.rail.open.contains(&g) {
            for i in 0..group.files.len() {
                section = section.child(file_row::<H>(v, p, g, i));
            }
        }
    }
    Some(section)
}

/// The list column; the stale row (and a note that instructions were changed) is its first row. Its arrows, its Cancel and the Read | Play pair are the Changes view's bar's.
pub fn column<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal) -> El {
    let current = (!v.lesson.walk.closing).then_some(v.lesson.walk.step);
    let mut steps = col().key("steps-list").w_full();
    for n in 0..v.steps().len() {
        steps = steps.child(step_row::<H>(v, p, n, current == Some(n)));
    }
    steps = steps.children(rest_section::<H>(v, p));
    // The steps and the groups of the rest are one roving group (one Tab stop, ↑ and ↓ between them); the notes above them are controls of their own.
    let rows = col().key("steps").w_full().px(8.0).pb(8.0).children(notes(s, v, p)).child(rundr_ui::roving::list(steps, "Steps"));
    let scroll = rundr_ui::scrolls::area(p, "step-scroll", rundr_ui::scrolls::Cue::Body, col().w_full().grow(1.0).min_h(0.0), rows);
    line_end(col().key("step-list").w(LIST_W).h_full().fill(p.bg_base), p.border).children((!v.steps().is_empty()).then(|| progress(v, p))).child(scroll)
}

// ---- stale ---------------------------------------------------------------------------------------------------------------------------

/// What a walkthrough has to say about itself, one row each: it is being written again, it is out of date, a run to write it again failed and it was kept, it was written with the
/// person's own instructions. At the top of the list; where there is no list, under the page's header.
pub fn notes<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal) -> Vec<El> {
    [regenerating_row::<H>(v, p), stale_row::<H>(s, v, p), crate::states::kept_row::<H>(v, p), crate::states::written_with(s, v, p)].into_iter().flatten().collect()
}

/// While a walkthrough that is being read is written again: its progress and Cancel, where the stale row stands, so that the bar's arrows stay where they are for the person still reading the old one.
fn regenerating_row<H: WalkHost>(v: &CV<H>, p: &Pal) -> Option<El> {
    if v.steps().is_empty() || !v.lesson.generation.running() {
        return None;
    }
    let (now, total) = crate::states::written(v).unwrap_or((1, 5));
    let said = format!("Writing\u{2026} {now} of {total}");
    Some(
        row()
            .key("walk-regenerating")
            .w_full()
            .h(32.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .role("status")
            .label(said.clone())
            .child(rundr_ui::widgets::spinner(kit(p), 14.0))
            .child(text(said).font(UI).color(p.muted).single_line().min_w(0.0).shrink().key("regenerating-words"))
            .child(el().key("grow").grow(1.0).min_w(0.0).a11y_hidden())
            .child(crate::states::cancel_small::<H>(p)),
    )
}

/// A walkthrough written for another range, or with other instructions: its row says "Out of date (abc1234)" (or "Instructions changed"; the figures are its tooltip) and, under it,
/// `Regenerate…` as a text button (it asks before it replaces anything). Nothing starts a run by itself.
pub fn stale_row<H: WalkHost>(s: &H, v: &CV<H>, p: &Pal) -> Option<El> {
    if !v.on_range() {
        return None;
    }
    let (_, detail) = stale::notice(v, crate::instructions::changed(v, s))?;
    let said = detail.first()?.clone();
    let head = match v.lesson.walkthrough.as_ref().and_then(stale::figures) {
        Some(f) => format!("Out of date ({})", f.written_for),
        None => "Instructions changed".to_owned(),
    };
    let regenerate = member(
        row()
            .key("stale-regenerate")
            .h(24.0)
            .px(8.0).radius(rundr_ui::tokens::radius::SMALL)
            .center()
            .self_start()
            .hover(p.hover)
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label("Regenerate walkthrough")
            .help("Regenerate the walkthrough for this change")
            .child(text("Regenerate\u{2026}").font(UI_MED).color(p.text)),
        p,
    )
    .on_press_tx(|s: &mut H, tx: &mut Tx| {
        s.run("change.generate", serde_json::Value::Null, tx);
        tx.blur();
    });
    let running = v.lesson.generation.running();
    Some(
        col()
            .key("walk-stale")
            .w_full()
            .px(8.0)
            .py(4.0)
            .gap(2.0)
            .role("status")
            .label(said.clone())
            .help(said.clone())
            .child(row().gap(6.0).center_y().h(24.0).child(caveat::mark(kit(p), "stale-mark", said.clone())).child(text(head).font(UI).color(p.muted).single_line().min_w(0.0).shrink().key("stale-words")))
            .children((!running).then(|| row().key("stale-action").pl(11.0).child(regenerate))),
    )
}

// ---- the button and the popover for a window with no room for the list -------------------------------------------------------------

/// "Step 4 of 4 ▾" (or "4/4 ▾" where the bar is short): the steps as a button, the popover's anchor.
pub fn menu_button<H: WalkHost>(v: &CV<H>, p: &Pal, short: bool) -> El {
    let label = crate::bar::steps_words(v, short);
    let open = v.lesson.rail.focus;
    let b = row()
        .key("step-rail-button")
        .h(CONTROL_H)
        .px(10.0)
        .gap(4.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(if open { p.layer2 } else { Color::TRANSPARENT })
        .hover(if open { p.layer2 } else { p.hover })
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .expanded(open)
        .label(format!("Steps: {label}"))
        .help(match v.step_count().outdated_tip() {
            Some(tip) => format!("Steps \u{b7} {tip}"),
            None => "Steps".to_owned(),
        })
        .child(opencode_ui::odometer::odometer("step-count", label, v.lesson.walk.step as f64, UI_MED, p.text))
        .child(icon(&ic::CHEVRON_DOWN, 16.0).color(p.icon_muted));
    row().key("step-rail-trigger").child(member(b, p).on_press_tx(|s: &mut H, tx: &mut Tx| {
        s.change_steps_dropdown();
        tx.blur();
    }))
}

/// One row of the popover: the number (a check once the step is done), the title, the eye of a step that asks for a close look.
fn pop_step<H: WalkHost>(v: &CV<H>, p: &Pal, n: usize, here: bool) -> El {
    let step = &v.steps()[n];
    let check = v.check_of(n);
    let current = !v.lesson.walk.closing && v.lesson.walk.step == n;
    let title = text(step.title.clone()).font(if current { UI_MED } else { UI }).color(p.text).truncate_fade().min_w(0.0).shrink().grow(1.0).key("label");
    let lead = if check == Check::Done { icon(&ic::CHECK, 14.0).color(p.accent).key("done") } else { text((n + 1).to_string()).font(NUMBER).color(p.muted).single_line().key("number") };
    let mut r = row()
        .key(format!("step-menu-{n}"))
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(if here { p.row_active } else { Color::TRANSPARENT })
        .hover(p.row_active)
        .hover_motion(INSTANT, INSTANT)
        .role("listitem")
        .label(format!("Step {}: {}", n + 1, step.title))
        .child(el().key("lead").w(16.0).items_center().child(lead))
        .child(title);
    if v.look_of(n).is_some() && check != Check::Done {
        r = r.child(icon(&ic::EYE, 14.0).color(p.icon_faint).key("look"));
    }
    if check == Check::Outdated {
        r = r.child(text("outdated").font(SMALL).color(p.muted).single_line().key("outdated"));
    }
    leaves_keys(r).on_press_tx(move |s: &mut H, tx: &mut Tx| {
        s.change_steps_pick(n, tx);
    })
}

pub trait StepsviewActs: WalkHost {
    /// A step picked in the popover: it is shown as a manual arrival and the popover closes.
    fn change_steps_pick(&mut self, n: usize, tx: &mut Tx) {
        self.walk_goto(n, tx);
        tx.blur();
    }
}
impl<H: WalkHost> StepsviewActs for H {}

/// The steps popover, open while the rail has the keys (`space s`, or a press on the button), under the button: a head ("Steps", how many are done), the
/// steps and the groups of the rest. The scrim under it closes it.
pub fn popover_layer<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, layer: &mut Vec<El>) {
    if !v.lesson.rail.focus || v.steps().is_empty() {
        return;
    }
    let items = v.rail_items();
    let mut list = col().w_full().padding(6.0).gap(2.0);
    for (at, item) in items.iter().enumerate() {
        let here = at == v.lesson.rail.cursor;
        match *item {
            RailItem::Step(n) => list = list.child(pop_step::<H>(v, p, n, here)),
            RailItem::Group(g) => {
                let group = &v.rest()[g];
                list = list.child(
                    leaves_keys(
                        row()
                            .key(format!("rest-{g}"))
                            .w_full()
                            .h(32.0)
                            .px(8.0)
                            .gap(8.0)
                            .center_y().radius(rundr_ui::tokens::radius::CONTROL)
                            .fill(if here { p.row_active } else { Color::TRANSPARENT })
                            .hover(p.row_active)
                            .hover_motion(INSTANT, INSTANT)
                            .role("listitem")
                            .label(format!("The rest: {}, {}", group.title, files_word(group.files.len())))
                            .child(el().key("lead").w(16.0).items_center().child(icon(&ic::CHEVRON_RIGHT, 16.0).color(p.icon_muted)))
                            .child(text(group.title.clone()).font(UI).color(p.muted).truncate_fade().min_w(0.0).shrink().grow(1.0).key("label"))
                            .child(text(group.files.len().to_string()).font(NUMBER).color(p.muted).single_line().key("count")),
                    )
                    .on_press_tx(|s: &mut H, tx: &mut Tx| {
                        s.walk_rest_page(tx);
                        tx.blur();
                    }),
                );
            }
            RailItem::File(..) => {}
        }
    }
    let list = rundr_ui::scrolls::area(p, "step-rail-list", rundr_ui::scrolls::Cue::List, col().w_full().max_h(360.0).min_h(0.0), list);
    let head = row()
        .key("step-rail-head")
        .w_full()
        .h(36.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .child(text("Steps").font(UI_MED).color(p.text).single_line().key("steps-title"))
        .child(text(v.step_count().of_words()).font(UI_SMALL).color(p.muted).single_line().key("steps-read"));
    let content = col().key("step-rail-popover").role("dialog").label("Steps").w(360.0).child(head).child(list);
    rundr_ui::list::under(s, p, "step-rail", "step-rail-trigger", Align::Start, "Steps", content, H::change_close_steps, false, layer);
}
