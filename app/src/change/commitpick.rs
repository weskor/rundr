//! The source picker: the control at the left of the Change view's header that says what is shown ("All changes · 7 commits", or "3 of 7 ·
//! the subject") and the popover it opens, a list of "All changes" and the range's commits, newest first: the short id, the subject (one line),
//! how long ago, `+N −M`, and a tick once every line of the commit that counts has been seen. A filter above the list finds a commit by its
//! subject or its id. The kit has no list with rows of this shape (its combobox takes a label and a detail), so the popover is the kit's own
//! pieces ([`popover::anchored`], [`popover::raised`], [`scrim`], a `TextInput` and a virtual column) with the combobox's keys.
//!
//! The control does not take the keyboard ([`super::view::leaves_keys`]), so however the popover closes the keys are the view's again;
//! `space c` opens it, and `]g` and `[g` move through the commits without it.

use super::layout::{self, band, control, space, ty};
use super::{ChangeView, since, uncommitted};
use super::commits::{Listing, Pick as Source, Tick, short};
use super::view::leaves_keys;
use crate::agents;
use crate::state::Rundr;
use crate::views;
use rune::{Color, Cursor, El, GrowthSpec, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Placement, TextInput, popover, scrim};
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// What the first row of the list, and the header's control without a commit, call the whole range.
pub const ALL: &str = "All changes";
/// What the footer of the popover says about removed lines: credit between a commit and the range goes by added lines.
pub const FOOTER: &str = "Removed lines count in All changes only";

const WIDTH: f32 = 560.0;
const ROW_H: f32 = layout::row::LIST;
const LIST_MAX: f32 = 336.0;
/// The control's least and most width in the header's first row, in points: it shrinks to the least before the row gives anything else up (see
/// `header`, which budgets the row with it).
pub(super) const MIN_W: f32 = 150.0;
/// How far the control's box starts inside the header's 14 pt inset (its box is at card + 8, so its open-state fill clears the card's edge by 8): the
/// header gives it this as a leading margin, and the control pads its content by the same, so the branch glyph is on the 14 pt line.
pub(super) const LEAD: f32 = space::LINE;
const MAX_W: f32 = 440.0;
/// The id of the "All changes" row; a commit's row is its full id.
const ALL_ID: &str = "all";
/// The id of the uncommitted changes' row.
pub(super) const WORKTREE_ID: &str = "worktree";

/// The popover's state: whether it is open, the filter, and the row the keys or the pointer chose.
#[derive(Debug, Default)]
pub struct Pick {
    open: bool,
    pub search: TextEdit,
    pub(super) highlight: Option<String>,
}

impl Pick {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens with an empty filter that has the keys.
    pub fn open(&mut self) {
        self.open = true;
        self.search = TextEdit::new("");
        self.search.focused = true;
        self.highlight = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.highlight = None;
    }
}

/// One row of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// `all`, or the commit's full id.
    pub id: String,
    pub short: String,
    pub subject: String,
    pub age: String,
    pub adds: u32,
    pub dels: u32,
    pub merge: bool,
    /// Every line of the commit that counts has been seen.
    pub done: bool,
    /// Every added line that counts is seen in All changes, and the commit removed lines (they count in its own view only).
    pub half: bool,
    /// What the view shows now.
    pub current: bool,
    /// The row's second line of words for "All changes": the commits and the figure.
    pub detail: String,
    /// The row cannot be chosen: the working tree is clean.
    pub disabled: bool,
}

/// The rows, "All changes" first and then the commits, newest first. `now_ms` is the wall clock the ages are counted from.
pub fn entries(v: &ChangeView, now_ms: u64) -> Vec<Entry> {
    let all = v.all_ref();
    let current = v.commit().map(|c| c.sha.as_str());
    let t = all.total();
    let figure = if t.lines_total > 0 { format!(" \u{b7} {} of {} lines seen", t.lines_seen, t.lines_total) } else { String::new() };
    let commits = all.commits.total.max(all.commits.list.len());
    let mut out = vec![Entry {
        id: ALL_ID.to_owned(),
        short: String::new(),
        subject: ALL.to_owned(),
        age: String::new(),
        adds: 0,
        dels: 0,
        merge: false,
        done: false,
        half: false,
        current: v.on_range(),
        detail: format!("{commits} {}{figure}", if commits == 1 { "commit" } else { "commits" }),
        disabled: false,
    }];
    // The uncommitted changes, after All changes and before the commits: pickable while the tree is dirty (or while they are shown), "Working tree clean" and
    // disabled while the last look found it clean. Before the first look there is no row.
    let tree = all.worktree.probe;
    if v.is_worktree() || tree.is_some() {
        let dirty = tree.filter(|p| p.files > 0);
        let shown = v.is_worktree();
        let (adds, dels, files) = dirty.map_or((0, 0, 0), |p| (p.additions, p.deletions, p.files));
        out.push(Entry {
            id: WORKTREE_ID.to_owned(),
            short: String::new(),
            subject: if dirty.is_some() || shown { uncommitted::TITLE.to_owned() } else { uncommitted::CLEAN.to_owned() },
            age: String::new(),
            adds,
            dels,
            merge: false,
            done: false,
            half: false,
            current: shown,
            detail: uncommitted::files_count(files),
            disabled: dirty.is_none() && !shown,
        });
    }
    // "Since the agent last stopped" and "Since my last look", after the uncommitted changes and before the commits: pickable once a snapshot is recorded (or
    // while shown), "Not recorded yet" and disabled before.
    for kind in [since::Kind::Stopped, since::Kind::Look] {
        let brief = all.worktree.since.brief(kind);
        let shown = v.source == super::commits::Source::Since(kind);
        out.push(Entry {
            id: since::id_of(kind).to_owned(),
            short: String::new(),
            subject: since::title(kind).to_owned(),
            age: String::new(),
            adds: 0,
            dels: 0,
            merge: false,
            done: false,
            half: false,
            current: shown,
            detail: brief.map_or_else(|| since::NOT_RECORDED.to_owned(), |b| since::when_text(kind, b.taken_at)),
            disabled: brief.is_none() && !shown && all.worktree.since.fixed.is_none(),
        });
    }
    let ticks = all.index.as_ref().map(|range| all.commits.ticks(range, &all.cover.file(), &all.cover.excluded())).unwrap_or_default();
    for c in &all.commits.list {
        out.push(Entry {
            id: c.sha.clone(),
            short: short(&c.sha).to_owned(),
            subject: c.subject.clone(),
            age: format!("{} ago", agents::duration(now_ms.saturating_sub((c.time.max(0) as u64) * 1000))),
            adds: c.additions,
            dels: c.deletions,
            merge: c.merge,
            done: ticks.get(&c.sha) == Some(&Tick::Done),
            half: ticks.get(&c.sha) == Some(&Tick::Half),
            current: current == Some(c.sha.as_str()),
            detail: String::new(),
            disabled: false,
        });
    }
    out
}

/// Case-insensitive subsequence matching, contiguous runs and word starts first: the kit's combobox scoring.
pub(crate) fn score(query: &str, value: &str) -> Option<i32> {
    let needle: Vec<char> = query.chars().collect();
    let (mut n, mut score, mut previous, mut boundary) = (0, 0, false, true);
    for c in value.to_lowercase().chars() {
        if n < needle.len() && c == needle[n] {
            score += 10 + if previous { 12 } else { 0 } + if boundary { 8 } else { 0 };
            previous = true;
            n += 1;
        } else {
            previous = false;
            score -= 1;
        }
        boundary = !c.is_alphanumeric();
    }
    (n == needle.len()).then_some(score)
}

/// The rows the filter keeps, best match first (the list's own order for an empty filter): a commit matches by its subject or its id.
pub fn filtered(entries: &[Entry], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return (0..entries.len()).collect();
    }
    let mut hits: Vec<(usize, i32)> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let by_id = (!e.short.is_empty()).then(|| score(&query, &e.short).or_else(|| e.id.starts_with(&query).then_some(50))).flatten();
            by_id.into_iter().chain(score(&query, &e.subject)).max().map(|s| (i, s))
        })
        .collect();
    hits.sort_by_key(|(i, s)| (std::cmp::Reverse(*s), *i));
    hits.into_iter().map(|(i, _)| i).collect()
}

pub(super) fn row_key(id: &str) -> String {
    format!("change-commits-option-{}", if id == ALL_ID || id == WORKTREE_ID || since::kind_of_id(id).is_some() { id } else { short(id) })
}

/// The row the keys are on: the chosen one when the filter still lists it; else, with nothing typed, what is shown now (the picker opens on
/// it, as a select does); else the first.
pub(super) fn active(pick: &Pick, entries: &[Entry], shown: &[usize]) -> Option<usize> {
    let chosen = pick.highlight.as_ref().and_then(|id| shown.iter().position(|&i| &entries[i].id == id));
    let current = pick.search.text.trim().is_empty().then(|| shown.iter().position(|&i| entries[i].current)).flatten();
    chosen.or(current).or((!shown.is_empty()).then_some(0))
}

/// About how wide the control draws with its words whole, between its least and most: the words in the weight it sets them in, the branch icon,
/// the chevron, the gap between them and the button's padding. What the header budgets its first row with; the control itself flexes.
pub(super) fn natural_w(v: &ChangeView, k: &Kit) -> f32 {
    let words = rune::text::measure(&v.source_text(), &[], TextStyle { weight: 560.0, ..k.ty.ui }, None).0;
    (words + 2.0 * layout::icon::REGULAR + 2.0 * space::XS + 2.0 * LEAD).clamp(MIN_W, MAX_W)
}

/// The header's control and, while it is open, the popover under it.
pub(super) fn build(s: &Rundr, v: &ChangeView, k: &Kit, layer: &mut Vec<El>) -> El {
    build_with(s, v, k, layer, 560.0)
}

/// [`build`] with the source's words in the weight `weight` (the `next` view sets them as OpenCode's source menu does, in 530).
pub(super) fn build_with(s: &Rundr, v: &ChangeView, k: &Kit, layer: &mut Vec<El>, weight: f32) -> El {
    let muted = k.c.icon_muted;
    let words = v.source_text();
    let open = s.change_commits.is_open();
    // A change with nothing in it, and nothing on disk to read instead, has nothing to choose: the control is there (the header does not jump) and off.
    let nothing = matches!(v.all_ref().load, super::Load::Empty) && v.all_ref().worktree.dirty().is_none() && v.on_range();
    // The words are cut with an ellipsis when the header is full (a long subject); the chevron is not.
    let button = Button::new(format!("Commits: {words}"))
        .disabled(nothing)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Large)
        .icon(&ic::BRANCH)
        .expanded(open)
        .label_with(move |font, ink| {
            row().key("source").gap(space::XS).center_y().min_w(0.0).shrink().child(text(words).font(TextStyle { weight, ..font }).color(ink).truncate().shrink().min_w(0.0).key("source-text")).child(icon(&ic::CHEVRON_DOWN, layout::icon::REGULAR).color(muted).key("source-chevron"))
        })
        .on_press_tx(|s: &mut Rundr, _tx: &mut Tx| {
            if s.change_commits.is_open() {
                s.change_commits.close();
            } else if let Some(id) = s.change_front().map(str::to_owned) {
                s.change_open_commits(&id);
            }
        })
        .build(k)
        .px(LEAD)
        .gap(space::XS)
        .justify_start()
        .key("change-commits-button")
        .shrink()
        .min_w(MIN_W)
        .max_w(MAX_W);
    let tip = match (&v.source, v.commit()) {
        (_, Some(commit)) => format!("Commit {} against {}", short(&commit.sha), commit.parent.as_deref().map_or("the empty tree".to_owned(), |p| format!("{}{}", if commit.merge { "its first parent " } else { "its parent " }, short(p)))),
        (super::commits::Source::Worktree, None) => "Uncommitted changes: the last commit against what is on disk now, staged, unstaged and untracked files together".to_owned(),
        (super::commits::Source::Since(kind), None) => format!("What changed in the working tree {}", v.since_text().unwrap_or_else(|| since::words(*kind).to_owned())),
        _ => "Choose what to read: All changes, the uncommitted changes or one commit".to_owned(),
    };
    let button = views::tip(leaves_keys(button), &tip).help_keys(["space", "c"]);
    let anchor = row().key("change-commits-trigger").shrink().min_w(MIN_W).ml(-LEAD).child(button);
    if open {
        popover_under(s, v, k, layer, "change-commits-trigger");
    }
    anchor
}

/// The picker's popover (and the scrim that closes it) under the element keyed `anchor`: the header's control has it under itself; a header without that
/// control (the next view's, outside Review) has it under what it has.
pub(super) fn popover_under(s: &Rundr, v: &ChangeView, k: &Kit, layer: &mut Vec<El>, anchor: &str) {
    // The `next` view's picker is OpenCode's list popover (`next::source`).
    if v.next.on {
        return super::next::source::popover(s, v, layer, anchor);
    }
    layer.push(scrim("change-commits-scrim", |s: &mut Rundr| s.change_commits.close()));
    layer.push(popover::anchored(k, popover::raised(k, content(s, v, k), k.radius.md), anchor, Placement::BottomStart, space::XS));
}

fn content(s: &Rundr, v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let entries = entries(v, rundr_core::model::now_ms());
    let shown = filtered(&entries, &s.change_commits.search.text);
    let at = active(&s.change_commits, &entries, &shown);
    let ids: Vec<String> = shown.iter().map(|&i| entries[i].id.clone()).collect();
    let key_ids = ids.clone();
    let field = TextInput::new(&s.change_commits.search)
        .plain()
        .leading_icon(k.glyph.search)
        .height(band::SECOND)
        .width(None)
        .placeholder("Find a commit by subject or id\u{2026}")
        .label("Find a commit")
        .on_edit(|s: &mut Rundr| &mut s.change_commits.search)
        .on_change(|s: &mut Rundr, _tx: &mut Tx| s.change_commits.highlight = None)
        .on_key(move |s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.change_commits_key(ev, &key_ids, at, tx))
        .build(k)
        .key("search");
    let mut rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtualize(ROW_H).reveal_selected(true);
    for (pos, &i) in shown.iter().enumerate() {
        rows = rows.child(entry_row(k, &entries[i], at == Some(pos), pos, shown.len()));
    }
    let empty = shown.is_empty();
    let viewport = col()
        .key("viewport")
        .role("listbox")
        .label("Commits")
        .w_full()
        .h((shown.len() as f32 * ROW_H).min(LIST_MAX))
        .shrink()
        .min_h(if empty { 0.0 } else { ROW_H })
        .scroll(ScrollSpec { stick_bottom: false })
        .clip_soft(0.0)
        .child(rows);
    let viewport = crate::scrolls::overlay(crate::theme::pal(k.dark), crate::scrolls::Cue::List, viewport);
    let none = el().key("empty").h(if empty { ROW_H } else { 0.0 }).px(space::SM).center_y().clip_soft(0.0).opacity(if empty { 1.0 } else { 0.0 }).child(text(empty_words(v)).font(k.ty.ui_compact).color(c.text_weak));
    let list = col().key("results").w_full().padding(space::XS).shrink().min_h(0.0).child(viewport).child(none);
    let footer = row().key("footer").w_full().h(layout::row::TALL).px(space::MD).center_y().child(text(FOOTER).font(k.ty.small).color(c.text_faint).single_line().key("footer-text"));
    col()
        .key("change-commits-popover")
        .role("dialog")
        .label("Commits")
        .w(WIDTH)
        .shrink()
        .min_h(0.0)
        .max_h(layout::dialog::max_h(super::fence::window_h()))
        .child(row().key("header").w_full().px(space::XS).child(field))
        .child(el().key("divider").w_full().h(space::HAIR).fill(c.border_weak).a11y_hidden())
        .child(list)
        .child(el().key("footer-divider").w_full().h(space::HAIR).fill(c.border_weak).a11y_hidden())
        .child(footer)
}

pub(super) fn empty_words(v: &ChangeView) -> String {
    match &v.all_ref().commits.state {
        Listing::NotAsked | Listing::Loading => "Reading the commits\u{2026}".to_owned(),
        Listing::Failed(message) => message.clone(),
        Listing::Ready => "No commit matches".to_owned(),
    }
}

/// One row: the tick's slot, the short id, the subject (cut with an ellipsis), the age, `+N` and `\u{2212}M`.
fn entry_row(k: &Kit, e: &Entry, active: bool, pos: usize, of: usize) -> El {
    let c = &k.c;
    let id = e.id.clone();
    let hover_id = e.id.clone();
    let label = if e.id == ALL_ID {
        format!("{ALL}, {}", e.detail)
    } else if e.id == WORKTREE_ID {
        if e.disabled { format!("{}, not available", e.subject) } else { format!("{}, {}", e.subject, e.detail) }
    } else if since::kind_of_id(&e.id).is_some() {
        format!("{}, {}", e.subject, e.detail)
    } else {
        format!("{} {}", e.short, e.subject)
    };
    // The tick is there only for a commit every line of which has been seen: a script finds it by its key.
    let mut slot = el().key("tick-slot").size(control::BOX, control::BOX).center().a11y_hidden();
    if e.done {
        slot = slot.child(icon(k.glyph.check_small, layout::icon::SMALL).color(c.success.icon).key("tick"));
    } else if e.half {
        slot = slot.child(icon(&ic::MINUS, layout::icon::SMALL).color(c.success.icon).key("tick-half").help(FOOTER));
    }
    let mut item = row()
        .key(row_key(&e.id))
        .role("option")
        .label(label)
        .position_in_set(pos + 1, of)
        .focus_selected(active)
        .w_full()
        .h(ROW_H)
        .px(space::SM)
        .gap(space::SM)
        .center_y()
        .radius(k.radius.sm)
        .fill(if active { c.hover } else { Color::TRANSPARENT })
        .cursor(Cursor::Pointer)
        .child(slot);
    if e.id == ALL_ID {
        item = item
            .child(text(ALL).font(k.ty.ui_compact).color(if e.current { c.text_accent } else { c.text_base }).single_line().key("subject"))
            .child(text(e.detail.clone()).font(k.ty.small).color(c.text_faint).grow(1.0).min_w(0.0).truncate().key("detail"));
    } else if e.id == WORKTREE_ID || since::kind_of_id(&e.id).is_some() {
        // The uncommitted changes: no id and no age, the file count where the age is, and the same `+N −M` column as a commit's. Clean, the row is disabled.
        // A "Since" source: the same, with the time of its snapshot where the count is, and no column of figures (the snapshot is only read when it is chosen).
        let ink = if e.disabled { c.text_faint } else if e.current { c.text_accent } else { c.text_base };
        item = item.child(el().key("sha").w(64.0).a11y_hidden());
        item = item.child(text(e.subject.clone()).font(k.ty.ui_compact).color(ink).grow(1.0).shrink().min_w(0.0).truncate().key("subject"));
        if e.id != WORKTREE_ID {
            item = item.child(text(e.detail.clone()).font(k.ty.small).color(c.text_faint).single_line().key("detail"));
        } else if !e.disabled {
            item = item
                .child(text(e.detail.clone()).font(k.ty.small).color(c.text_faint).single_line().key("detail"))
                .child(row().key("delta").gap(space::XS).w(72.0).justify_end().child(text(format!("+{}", e.adds)).font(ty::list_code(k)).color(c.success.fg).single_line().key("adds")).child(text(format!("\u{2212}{}", e.dels)).font(ty::list_code(k)).color(c.danger.fg).single_line().key("dels")));
        }
    } else {
        let sha_color = if e.current { c.text_accent } else { c.text_muted };
        item = item.child(text(e.short.clone()).font(ty::list_code(k)).color(sha_color).single_line().key("sha").w(64.0));
        item = item.child(text(e.subject.clone()).font(k.ty.ui_compact).color(c.text_base).grow(1.0).shrink().min_w(0.0).truncate().key("subject"));
        if e.merge {
            item = item.child(text("merge").font(k.ty.small).color(c.text_faint).single_line().key("merge"));
        }
        item = item
            .child(text(e.age.clone()).font(k.ty.small).color(c.text_faint).single_line().key("age"))
            .child(row().key("delta").gap(space::XS).w(72.0).justify_end().child(text(format!("+{}", e.adds)).font(ty::list_code(k)).color(c.success.fg).single_line().key("adds")).child(text(format!("\u{2212}{}", e.dels)).font(ty::list_code(k)).color(c.danger.fg).single_line().key("dels")));
    }
    item.disabled(e.disabled).on_hover(move |s: &mut Rundr| s.change_commits.highlight = Some(hover_id.clone())).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_commits_choose(&id, tx))
}

impl Rundr {
    /// A row was chosen (a press, or Enter): the popover closes and the view shows it.
    pub fn change_commits_choose(&mut self, id: &str, tx: &mut Tx) {
        self.change_commits.close();
        tx.blur();
        let Some(space) = self.change_front().map(str::to_owned) else { return };
        let want = match id {
            ALL_ID => Source::All,
            WORKTREE_ID => Source::Worktree,
            since::STOPPED_ID => Source::Since(since::Kind::Stopped),
            since::LOOK_ID => Source::Since(since::Kind::Look),
            sha => Source::Commit(sha.to_owned()),
        };
        if let Err(message) = self.change_pick_source(&space, want, tx) {
            self.toast("Commits", message, false, None);
        }
    }

    /// A key typed in the filter: Escape closes, Enter chooses, the arrows (and ctrl-n and ctrl-p) move the highlight, wrapping, and PageUp,
    /// PageDown, Home and End (with an empty filter) jump. `ids` are the rows listed and `at` the one the highlight is on. Whether it was taken.
    pub(super) fn change_commits_key(&mut self, ev: &KeyEvent, ids: &[String], at: Option<usize>, tx: &mut Tx) -> bool {
        if self.change_commits.search.is_composing() {
            return false;
        }
        if ev.key == Key::Escape {
            if !tx.key_repeat() {
                self.change_commits.close();
                tx.blur();
            }
            return true;
        }
        if ev.mods.alt || ev.mods.logo {
            return false;
        }
        if ev.key == Key::Enter {
            if !tx.key_repeat() && let Some(id) = at.and_then(|i| ids.get(i)).cloned() {
                self.change_commits_choose(&id, tx);
            }
            return true;
        }
        let control = ev.mods.ctrl && !ev.mods.shift;
        let page = (LIST_MAX / ROW_H) as isize - 1;
        let step: isize = match &ev.key {
            Key::PageDown | Key::PageUp | Key::Home | Key::End if ev.mods.cmd || ev.mods.ctrl || ev.mods.shift => return false,
            Key::PageDown => page,
            Key::PageUp => -page,
            Key::End if self.change_commits.search.text.is_empty() => isize::MAX,
            Key::Home if self.change_commits.search.text.is_empty() => isize::MIN,
            Key::Down if !ev.mods.cmd && !ev.mods.ctrl => 1,
            Key::Up if !ev.mods.cmd && !ev.mods.ctrl => -1,
            Key::Text(c) if control && c == "n" => 1,
            Key::Text(c) if control && c == "p" => -1,
            Key::Command('n') if control => 1,
            Key::Command('p') if control => -1,
            _ => return false,
        };
        if ids.is_empty() {
            return true;
        }
        let now = at.unwrap_or(0) as isize;
        // The arrows loop; the jumps stop at the ends.
        let to = if step.unsigned_abs() == 1 { (now + step).rem_euclid(ids.len() as isize) } else { now.saturating_add(step).clamp(0, ids.len() as isize - 1) } as usize;
        self.change_commits.highlight = Some(ids[to].clone());
        tx.scroll_into_view(row_key(&ids[to]));
        true
    }
}

// ---- the walkthrough in a commit's view ---------------------------------------------------------------------------------------

/// What Walkthrough mode shows while a commit or the uncommitted changes are the source: the walkthrough explains All changes, so a card says so, with the
/// way back and, for a commit, the steps that are about its files, as links to them.
pub(super) fn walkthrough_card(v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let paths: std::collections::HashSet<&str> = v.index.iter().flat_map(|i| i.files.iter().map(|f| f.path.as_str())).collect();
    let steps: Vec<(usize, &str)> = v.all_ref().steps().iter().enumerate().filter(|(_, st)| st.paths().iter().any(|p| paths.contains(p))).map(|(n, st)| (n, st.title.as_str())).collect();
    let back = Button::new("Go to All changes")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Regular)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.commit", json!({ "to": "all" }), tx))
        .build(k)
        .key("commit-card-all");
    // What is on disk and not committed has no walkthrough (nothing is generated for it): the card says so and nothing else.
    let worktree = v.is_local_tree();
    let (title, detail) = if worktree {
        ("Walkthroughs cover committed changes", "They are written for the commits of the change. What is on disk and not committed yet is read in Review.")
    } else {
        ("The walkthrough covers all changes", "It explains the whole change, so it is read in All changes. This commit is one part of it.")
    };
    let mut under = col().key("commit-card-actions").gap(space::MD).child(leaves_keys(back));
    if !steps.is_empty() && !worktree {
        let mut list = col().key("commit-steps").w_full().items_start().child(text("Steps in this commit's files").font(ty::group_label(k)).color(c.text_faint).key("heading"));
        for (n, title) in steps {
            let link = Button::new(format!("{}. {title}", n + 1)).variant(ButtonVariant::Ghost).control_size(ControlSize::Small).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_commit_step(n, tx)).build(k).key(format!("commit-step-{n}"));
            list = list.child(leaves_keys(link));
        }
        under = under.child(list);
    }
    super::view::state_card(k, if worktree { "worktree-walkthrough" } else { "commit-walkthrough" }, title, vec![("detail", detail.to_owned(), c.text_muted)], Some(under))
}
