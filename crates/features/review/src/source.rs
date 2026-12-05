//! The source picker of the Changes view, in OpenCode's LIST look (the model dialog's `search-list`): a 12 pt surface, a search row of 36 (the 28 pt field and its
//! 4 pt on each side) over a 0.5 pt rule, rows of 32 with the lit one on `row_active`, and under them one faint line. Which rows there are, how the filter
//! scores them, what the keys do (`Rundr::change_commits_key`) and what choosing one does are `change::commitpick`'s: only the surface
//! and its rows are drawn anew.

use crate::prelude::*;
use rundr_ui::tokens::ty;
use crate::commitpick::self;
use rundr_change::commitpick::{ALL, Entry, FOOTER};
use super::{fence};
use opencode_ui::palette::Pal;
use opencode_ui::popover::{self, LIST, List, Opt};
use opencode_ui::popup::Align;
use opencode_ui::style::{UI, UI_SMALL};
use rune::{Color, El, Tx, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;

/// The popover's width and the most height its rows take before they scroll.
const WIDTH: f32 = 560.0;
const LIST_MAX: f32 = 336.0;

/// A commit's id in the code's face, and the `+N −M` column.
const ID: rune::TextStyle = ty::MONO;

/// The picker's popover (and the scrim that closes it) under the element keyed `anchor`.
pub fn popover<H: ReviewHost>(s: &H, v: &CV<H>, layer: &mut Vec<El>, anchor: &str) {
    let p = crate::pal(s);
    let entries = crate::commitpick::entries(v, rundr_core::model::now_ms());
    let shown = commitpick::filtered(&entries, &s.review().commits_pick.search.text);
    let at = commitpick::active(&s.review().commits_pick, &entries, &shown);
    let ids: Vec<String> = shown.iter().map(|&i| entries[i].id.clone()).collect();
    let field = popover::search_field(p, "search", &s.review().commits_pick.search, "Find a commit by subject or id\u{2026}")
        .label("Find a commit")
        .on_edit(|s: &mut H| &mut s.review_mut().commits_pick.search)
        .on_input_change(|s: &mut H, _tx: &mut Tx| s.review_mut().commits_pick.highlight = None)
        .on_input_key(move |s: &mut H, ev: &rune::KeyEvent, tx: &mut Tx| s.change_commits_key(ev, &ids, at, tx));
    let mut list = List::new("change-commits-rows", LIST);
    // Two groups under faint heads while nothing is typed (a search lists by score, in no group): the ranges, then the commits.
    let grouped = s.review().commits_pick.search.text.trim().is_empty();
    let mut group = "";
    for (pos, &i) in shown.iter().enumerate() {
        let of = if entries[i].short.is_empty() { "Ranges" } else { "Commits" };
        if grouped && of != group {
            group = of;
            list.other(row().key(format!("group-{}", of.to_lowercase())).h(LIST.row_h).px(LIST.pad_l).center_y().child(text(of).font(ty::SECTION).color(p.muted).single_line()), LIST.row_h);
        }
        list.row(entry::<H>(p, &entries[i], at == Some(pos)));
    }
    if shown.is_empty() {
        list.other(row().key("empty").h(LIST.row_h).px(LIST.pad_l).center_y().child(text(commitpick::empty_words(v)).font(UI).color(p.muted)), LIST.row_h);
    }
    let content = col()
        .key("change-commits-popover")
        .role("dialog")
        .label("Commits")
        .w(WIDTH)
        .shrink()
        .min_h(0.0)
        .max_h(rundr_ui::layout::dialog::max_h(fence::window_h()))
        .child(popover::search_row(p, "change-commits-search", field, Vec::new()))
        .child(rundr_ui::scrolls::bar(p, list.build("change-commits-list", LIST_MAX)));
    rundr_ui::list::under(s, p, "change-commits", anchor, Align::Start, "Commits", content, |s: &mut H| s.review_mut().commits_pick.close(), false, layer);
}

/// The tick's slot: a check once every line of the commit that counts has been seen, a minus where only its added lines have (removed lines count in All
/// changes only).
fn tick(p: &Pal, e: &Entry) -> El {
    let slot = el().key("tick-slot").size(16.0, 16.0).center().a11y_hidden();
    if e.done {
        slot.child(icon(&ic::CHECK_SMALL, 16.0).color(p.success).key("tick"))
    } else if e.half {
        slot.child(icon(&ic::MINUS, 14.0).color(p.success).key("tick-half").help(FOOTER))
    } else {
        slot
    }
}

fn delta(p: &Pal, e: &Entry) -> El {
    row()
        .key("delta")
        .gap(4.0)
        .w(72.0)
        .justify_end()
        // A side that is 0 is left out.
        .children((e.adds > 0).then(|| text(format!("+{}", e.adds)).font(ID).color(p.diff.add_text).single_line().key("adds")))
        .children((e.dels > 0).then(|| text(format!("\u{2212}{}", e.dels)).font(ID).color(p.diff.del_text).single_line().key("dels")))
}

fn faint(p: &Pal, key: &'static str, words: &str) -> El {
    text(words.to_owned()).font(UI_SMALL).color(p.muted).single_line().key(key)
}

/// One row: the tick's slot, the short id, the subject (cut with a fade), the age, `+N` and `−M`; a check at the end of the one the view shows.
fn entry<H: ReviewHost>(p: &Pal, e: &Entry, lit: bool) -> El {
    let id = e.id.clone();
    let hover = e.id.clone();
    let label = if e.id == "all" {
        format!("{ALL}, {}", e.detail)
    } else if e.id == "worktree" {
        if e.disabled { format!("{}, not available", e.subject) } else { format!("{}, {}", e.subject, e.detail) }
    } else if rundr_change::since::kind_of_id(&e.id).is_some() {
        format!("{}, {}", e.subject, e.detail)
    } else {
        format!("{} {}", e.short, e.subject)
    };
    let mut opt = Opt::new(commitpick::row_key(&e.id), e.subject.clone()).role("option").active(lit && !e.disabled).checked(e.current).disabled(e.disabled);
    let mut lead = row().key("lead").gap(8.0).center_y().child(tick(p, e));
    if e.id == "all" {
        opt = opt.medium(true).trailing(faint(p, "detail", &e.detail));
    } else if e.id == "worktree" || rundr_change::since::kind_of_id(&e.id).is_some() {
        lead = lead.child(el().key("sha").w(64.0).a11y_hidden());
        // The uncommitted changes show their figures; a "Since" source says when its snapshot was taken (or that none is recorded), disabled or not.
        if e.id != "worktree" {
            opt = opt.trailing(faint(p, "detail", &e.detail));
        } else if !e.disabled {
            opt = opt.trailing(faint(p, "detail", &e.detail)).trailing(delta(p, e));
        }
    } else {
        lead = lead.child(text(e.short.clone()).font(ID).color(p.muted).single_line().key("sha").w(64.0));
        if e.merge {
            opt = opt.trailing(faint(p, "merge", "merge"));
        }
        opt = opt.trailing(faint(p, "age", &e.age)).trailing(delta(p, e));
    }
    let row = popover::option_tx::<H>(
        p,
        LIST,
        opt.lead(lead),
        move |s: &mut H, _tx: &mut Tx| s.review_mut().commits_pick.highlight = Some(hover.clone()),
        move |s: &mut H, tx: &mut Tx| s.change_commits_choose(&id, tx),
    );
    row.label(label).fill(if lit && !e.disabled { p.row_active } else { Color::TRANSPARENT })
}
