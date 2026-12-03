//! The source picker: the control at the left of the Change view's header that says what is shown ("All changes · 7 commits", or "3 of 7 ·
//! the subject") and the popover it opens, a list of "All changes" and the range's commits, newest first: the short id, the subject (one line),
//! how long ago, `+N −M`, and a tick once every line of the commit that counts has been seen. A filter above the list finds a commit by its
//! subject or its id. The kit has no list with rows of this shape (its combobox takes a label and a detail), so the popover is the kit's own
//! pieces ([`popover::anchored`], [`popover::raised`], [`scrim`], a `TextInput` and a virtual column) with the combobox's keys.
//!
//! The control does not take the keyboard ([`rundr_ui::buttons::leaves_keys`]), so however the popover closes the keys are the view's again;
//! `space c` opens it, and `]g` and `[g` move through the commits without it.

use rundr_ui::layout::{self, space};
use super::{ChangeView, since, uncommitted};
use super::commits::{Listing, Pick as Source, Tick, short};
use rundr_ui::buttons::leaves_keys;
use crate::agents;
use crate::state::Rundr;
use rune::{El, Key, KeyEvent, TextEdit, TextStyle, Tx, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};
use rune_theme_opencode::icons as ic;
use rundr_ui::fuzzy::score;

/// What the first row of the list, and the header's control without a commit, call the whole range.
pub const ALL: &str = "All changes";
/// What the footer of the popover says about removed lines: credit between a commit and the range goes by added lines.
pub const FOOTER: &str = "Removed lines count in All changes only";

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
    for kind in [rundr_explain::snapshot::Kind::Stopped, rundr_explain::snapshot::Kind::Look] {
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

/// [`build`] with the source's words in the weight `weight` (the Changes view sets them as OpenCode's source menu does, in 530).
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
    let button = rundr_ui::widgets::tip(leaves_keys(button), &tip).help_keys(["space", "c"]);
    let anchor = row().key("change-commits-trigger").shrink().min_w(MIN_W).ml(-LEAD).child(button);
    if open {
        popover_under(s, v, k, layer, "change-commits-trigger");
    }
    anchor
}

/// The picker's popover (and the scrim that closes it) under the element keyed `anchor`: the header's control has it under itself; a header without that
/// control (the Changes view's, outside Review) has it under what it has.
pub(super) fn popover_under(s: &Rundr, v: &ChangeView, k: &Kit, layer: &mut Vec<El>, anchor: &str) {
    let _ = k;
    super::source::popover(s, v, layer, anchor)
}

pub(super) fn empty_words(v: &ChangeView) -> String {
    match &v.all_ref().commits.state {
        Listing::NotAsked | Listing::Loading => "Reading the commits\u{2026}".to_owned(),
        Listing::Failed(message) => message.clone(),
        Listing::Ready => "No commit matches".to_owned(),
    }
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
            since::STOPPED_ID => Source::Since(rundr_explain::snapshot::Kind::Stopped),
            since::LOOK_ID => Source::Since(rundr_explain::snapshot::Kind::Look),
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

