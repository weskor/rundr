//! The source picker: the control at the left of the Change view's header that says what is shown ("All changes · 7 commits", or "3 of 7 ·
//! the subject") and the popover it opens, a list of "All changes" and the range's commits, newest first: the short id, the subject (one line),
//! how long ago, `+N −M`, and a tick once every line of the commit that counts has been seen. A filter above the list finds a commit by its
//! subject or its id. The kit has no list with rows of this shape (its combobox takes a label and a detail), so the popover is the kit's own
//! pieces ([`popover::anchored`], [`popover::raised`], [`scrim`], a `TextInput` and a virtual column) with the combobox's keys.
//!
//! The control does not take the keyboard ([`rundr_ui::buttons::leaves_keys`]), so however the popover closes the keys are the view's again;
//! `space c` opens it, and `]g` and `[g` move through the commits without it.

use crate::prelude::*;
use rundr_ui::layout::{self, space};
use rundr_change::commitpick::{ALL_ID, Entry, WORKTREE_ID};
use rundr_change::commits::{Listing, Pick as Source, short};
use rune::{El, Key, KeyEvent, TextEdit, Tx, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};
use rune_theme_opencode::icons as ic;
use rundr_ui::fuzzy::score;

const ROW_H: f32 = layout::row::LIST;
const LIST_MAX: f32 = 336.0;
/// The control's least and most width in the header's first row, in points: it shrinks to the least before the row gives anything else up (see
/// `header`, which budgets the row with it).
pub(super) const MIN_W: f32 = 150.0;
/// How far the control's box starts inside the header's 14 pt inset (its box is at card + 8, so its open-state fill clears the card's edge by 8): the
/// header gives it this as a leading margin, and the control pads its content by the same, so the branch glyph is on the 14 pt line.
pub(super) const LEAD: f32 = space::LINE;
const MAX_W: f32 = 440.0;
/// What the control takes with its name gone: the branch glyph, the chevron and the button's padding (the bar's `Source` at its leanest).
pub(super) const ICON_W: f32 = 2.0 * layout::icon::REGULAR + 2.0 * LEAD + space::XS;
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

/// The rows, "All changes" first and then the uncommitted changes, the snapshots and the commits (see `rundr_change::commitpick::entries`), with the times the way the window says them.
pub fn entries<V: ReviewViews>(v: &Change<V>, now_ms: u64) -> Vec<Entry> {
    rundr_change::commitpick::entries(v, now_ms, &|at| rundr_change::since::clock(at, v.views.seams_allowed()))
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
    format!("change-commits-option-{}", if id == ALL_ID || id == WORKTREE_ID || rundr_change::since::kind_of_id(id).is_some() { id } else { short(id) })
}

/// The row the keys are on: the chosen one when the filter still lists it; else, with nothing typed, what is shown now (the picker opens on
/// it, as a select does); else the first.
pub fn active(pick: &Pick, entries: &[Entry], shown: &[usize]) -> Option<usize> {
    let chosen = pick.highlight.as_ref().and_then(|id| shown.iter().position(|&i| &entries[i].id == id));
    let current = pick.search.text.trim().is_empty().then(|| shown.iter().position(|&i| entries[i].current)).flatten();
    chosen.or(current).or((!shown.is_empty()).then_some(0))
}

/// The control's words: what is shown, and for a "Since" source the time of its snapshot (`Since your note \u{b7} 14:02`), which the bar used to say again in a sentence.
fn source_words<V: ReviewViews>(v: &Change<V>) -> String {
    match crate::since::since_clock(v) {
        Some(at) => format!("{} \u{b7} {at}", v.source_text()),
        None => v.source_text(),
    }
}

/// About how wide the control draws with its words whole, between its least and most: the words in the weight it sets them in, the branch icon,
/// the chevron, the gap between them and the button's padding. What the header budgets its first row with; the control itself flexes.
pub(super) fn natural_w<V: ReviewViews>(v: &Change<V>) -> f32 {
    let words = rune::text::measure(&source_words(v), &[], rundr_ui::tokens::ty::UI_MED, None).0;
    (words + 2.0 * layout::icon::REGULAR + 2.0 * space::XS + 2.0 * LEAD).clamp(MIN_W, MAX_W)
}

/// The source control with its words in `ty::UI_MED` (as OpenCode's source menu sets them). `icon_only`: the words are left out, the
/// branch glyph and the chevron stay (the tooltip says what is shown).
pub(super) fn build_with<H: ReviewHost>(s: &H, v: &CV<H>, k: &Kit, layer: &mut Vec<El>, icon_only: bool) -> El {
    let muted = k.c.icon_muted;
    let words = source_words(v);
    let open = s.review().commits_pick.is_open();
    // A change with nothing in it, and nothing on disk to read instead, has nothing to choose: the control is there (the header does not jump) and off.
    let nothing = matches!(v.all_ref().subject.load, rundr_change::Load::Empty) && v.all_ref().subject.worktree.dirty().is_none() && v.on_range();
    // The words are cut with an ellipsis when the header is full (a long subject); the chevron is not.
    let button = Button::new(format!("Commits: {words}"))
        .disabled(nothing)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Large)
        .icon(&ic::BRANCH)
        .expanded(open)
        .label_with(move |_font, ink| {
            let chevron = icon(&ic::CHEVRON_DOWN, layout::icon::REGULAR).color(muted).key("source-chevron");
            let mut label = row().key("source").gap(space::XS).center_y().min_w(0.0).shrink();
            if !icon_only {
                label = label.child(text(words).font(rundr_ui::tokens::ty::UI_MED).color(ink).truncate().shrink().min_w(0.0).key("source-text"));
            }
            label.child(chevron)
        })
        .on_press_tx(|s: &mut H, _tx: &mut Tx| {
            if s.review_mut().commits_pick.is_open() {
                s.review_mut().commits_pick.close();
            } else if let Some(id) = s.change_front().map(str::to_owned) {
                s.change_open_commits(&id);
            }
        })
        .build(k)
        .px(LEAD)
        .gap(space::XS)
        .justify_start()
        .key("change-commits-button");
    let button = if icon_only { button } else { button.shrink().min_w(MIN_W).max_w(MAX_W) };
    let tip = match (&v.subject.source, v.commit()) {
        (_, Some(commit)) => format!("Commit {} against {}", short(&commit.sha), commit.parent.as_deref().map_or("the empty tree".to_owned(), |p| format!("{}{}", if commit.merge { "its first parent " } else { "its parent " }, short(p)))),
        (rundr_change::commits::Source::Worktree, None) => "Uncommitted changes: the last commit against what is on disk now, staged, unstaged and untracked files together".to_owned(),
        (rundr_change::commits::Source::Since(kind), None) => format!("What changed in the working tree {}", v.since_text().unwrap_or_else(|| rundr_change::since::words(*kind).to_owned())),
        _ => "Choose what to read: All changes, the uncommitted changes or one commit".to_owned(),
    };
    let button = rundr_ui::widgets::help_keys(rundr_ui::widgets::tip(rundr_ui::buttons::member(button, rundr_ui::theme::pal(k.dark)), &tip), ["space", "c"]);
    let anchor = row().key("change-commits-trigger").ml(-LEAD).child(button);
    let anchor = if icon_only { anchor } else { anchor.shrink().min_w(MIN_W) };
    if open {
        popover_under(s, v, k, layer, "change-commits-trigger");
    }
    anchor
}

/// The picker's popover (and the scrim that closes it) under the element keyed `anchor`: the header's control has it under itself; a header without that
/// control (the Changes view's, outside Review) has it under what it has.
pub fn popover_under<H: ReviewHost>(s: &H, v: &CV<H>, k: &Kit, layer: &mut Vec<El>, anchor: &str) {
    let _ = k;
    crate::source::popover(s, v, layer, anchor)
}

pub(super) fn empty_words<V: ReviewViews>(v: &Change<V>) -> String {
    match &v.all_ref().subject.commits.state {
        Listing::NotAsked | Listing::Loading => "Reading the commits\u{2026}".to_owned(),
        Listing::Failed(message) => message.clone(),
        Listing::Ready => "No commit matches".to_owned(),
    }
}

pub trait CommitpickActs: ReviewHost {
    /// A row was chosen (a press, or Enter): the popover closes and the view shows it.
    fn change_commits_choose(&mut self, id: &str, tx: &mut Tx) {
        self.review_mut().commits_pick.close();
        tx.blur();
        let Some(space) = self.change_front().map(str::to_owned) else { return };
        let want = match id {
            ALL_ID => Source::All,
            WORKTREE_ID => Source::Worktree,
            rundr_change::since::STOPPED_ID => Source::Since(rundr_explain::snapshot::Kind::Stopped),
            rundr_change::since::LOOK_ID => Source::Since(rundr_explain::snapshot::Kind::Look),
            rundr_change::since::SEND_ID => Source::Since(rundr_explain::snapshot::Kind::Send),
            sha => Source::Commit(sha.to_owned()),
        };
        if let Err(message) = self.change_pick_source(&space, want, tx) {
            self.toast("Commits", &message, false);
        }
    }

    /// A key typed in the filter: Escape closes, Enter chooses, the arrows (and ctrl-n and ctrl-p) move the highlight, wrapping, and PageUp,
    /// PageDown, Home and End (with an empty filter) jump. `rows` are the rows listed (their ids, and whether each can be chosen: a "Since" source with no snapshot cannot) and `at` the one the highlight is on;
    /// the highlight skips the rows that cannot be chosen. Whether it was taken.
    fn change_commits_key(&mut self, ev: &KeyEvent, rows: &[(String, bool)], at: Option<usize>, tx: &mut Tx) -> bool {
        if self.review_mut().commits_pick.search.is_composing() {
            return false;
        }
        if ev.key == Key::Escape {
            if !tx.key_repeat() {
                self.review_mut().commits_pick.close();
                tx.blur();
            }
            return true;
        }
        if ev.mods.alt || ev.mods.logo {
            return false;
        }
        if ev.key == Key::Enter {
            if !tx.key_repeat() && let Some((id, _)) = at.and_then(|i| rows.get(i)).filter(|(_, on)| *on).cloned() {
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
            Key::End if self.review_mut().commits_pick.search.text.is_empty() => isize::MAX,
            Key::Home if self.review_mut().commits_pick.search.text.is_empty() => isize::MIN,
            Key::Down if !ev.mods.cmd && !ev.mods.ctrl => 1,
            Key::Up if !ev.mods.cmd && !ev.mods.ctrl => -1,
            Key::Text(c) if control && c == "n" => 1,
            Key::Text(c) if control && c == "p" => -1,
            Key::Command('n') if control => 1,
            Key::Command('p') if control => -1,
            _ => return false,
        };
        let on: Vec<bool> = rows.iter().map(|(_, on)| *on).collect();
        if let Some(to) = lit_after(&on, at, step) {
            self.review_mut().commits_pick.highlight = Some(rows[to].0.clone());
            tx.scroll_into_view(row_key(&rows[to].0));
        }
        true
    }
}

/// The row the highlight moves to from `at` by `step` over rows of which `on` says which can be chosen. A step of one loops and goes on to the next row that can be chosen; a longer one (a page, the ends) stops at
/// the ends, and a row that cannot be chosen gives way to the nearest one that can, looking back the way it came. `None` when no row can be chosen.
pub fn lit_after(on: &[bool], at: Option<usize>, step: isize) -> Option<usize> {
    let n = on.len() as isize;
    if !on.iter().any(|on| *on) {
        return None;
    }
    let now = at.unwrap_or(0) as isize;
    if step.unsigned_abs() == 1 {
        return (1..=n).map(|k| (now + step * k).rem_euclid(n) as usize).find(|&i| on[i]);
    }
    let to = now.saturating_add(step).clamp(0, n - 1);
    let dir = if step > 0 { -1 } else { 1 };
    (0..n).flat_map(|k| [to + dir * k, to - dir * k]).filter(|i| (0..n).contains(i)).map(|i| i as usize).find(|&i| on[i])
}

impl<H: ReviewHost> CommitpickActs for H {}

// ---- the walkthrough in a commit's view ---------------------------------------------------------------------------------------


#[cfg(test)]
mod tests {
    use super::lit_after;

    #[test]
    fn the_highlight_never_rests_on_a_row_that_cannot_be_chosen() {
        let on = [true, false, false, true, true, false];
        // One step loops, over the rows that cannot be chosen.
        assert_eq!(lit_after(&on, Some(0), 1), Some(3));
        assert_eq!(lit_after(&on, Some(4), 1), Some(0));
        assert_eq!(lit_after(&on, Some(3), -1), Some(0));
        assert_eq!(lit_after(&on, Some(0), -1), Some(4));
        // A jump stops at the ends and gives way to the nearest row that can be chosen, looking back the way it came.
        assert_eq!(lit_after(&on, Some(0), isize::MAX), Some(4));
        assert_eq!(lit_after(&on, Some(4), isize::MIN), Some(0));
        assert_eq!(lit_after(&on, Some(0), 2), Some(3));
        // Nothing can be chosen: it does not move.
        assert_eq!(lit_after(&[false, false], Some(0), 1), None);
        assert_eq!(lit_after(&[], None, 1), None);
    }
}
