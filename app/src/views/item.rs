//! The review surface of one work item, over the window like the board: a head (the request, what is compared with what,
//! the actions), the changed files as the kit's file tree on the left, and the kit's diff view on the right (unified or
//! split, syntax-coloured, unchanged ranges that open, the request's unresolved threads under their lines, line
//! selection). Under the diff, when lines are selected, a note field sends them to the worker.
//!
//! Nothing here draws a diff, a tree or Markdown itself: `rune_kit::diff::DiffView`, `rune_kit::Tree` and
//! `rune_kit::Markdown` do, from the state in `item_review.rs`.

use super::review::{ink_on, state_word, tone};
use crate::item_review::{Phase, Threads, Why};
use crate::state::Rundr;
use rundr_lead::diff::{Change, Omitted};
use rundr_lead::{Approval, CheckState, ReviewState, Thread, WorkItem};
use rune::{Cx, El, KeyEvent, SpringPair, Transition, Tx, col, el, row, text};
use rune_kit::diff::{Annotation, DiffMode, DiffView, FoldRow, Side};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, Markdown, SegmentedControl, TextInput, Tree, TreeItem};
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// The file tree's width.
const FILES_W: f32 = 288.0;

pub fn item(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let size = cx.layout_size("window").unwrap_or([1000.0, 700.0]);
    let width = super::centred(size[0], (size[0] * 0.96).max(760.0).min(size[0] - 16.0).max(520.0));
    let height = (size[1] * 0.92).max(420.0);
    let Some(work) = s.reviewed_item() else {
        // The item left the work list while its surface was open.
        let gone = col().key("item").w(width).h(200.0).radius(k.radius.lg).fill(c.layer_01).center().child(text("This work item is gone.").font(k.ty.ui).color(c.text_muted));
        layer.extend(super::modal(k, "item", Some((size[1] * 0.04).round()), super::elevate(k, gone.modal(true, |s: &mut Rundr| s.close_overlay()), &k.elevation.overlay)));
        return;
    };
    let r = &s.item_review;
    let body = match &r.phase {
        Phase::Ready => ready(s, k),
        phase => notice(s, k, phase),
    };
    let card = col()
        .key("item")
        .w(width)
        .h(height)
        .radius(k.radius.lg)
        .clip_rounded(k.radius.lg)
        .fill(c.layer_01)
        .motion(k.motion.overlay)
        .role("dialog")
        .label(format!("Review of {}", work.branch))
        .modal(true, |s: &mut Rundr| s.close_overlay())
        .child(head(s, k, work))
        .child(body);
    layer.extend(super::modal(k, "item", Some((size[1] * 0.04).round()), super::elevate(k, card, &k.elevation.overlay)));
}

// ---- the head ----------------------------------------------------------------------------

fn head(s: &Rundr, k: &Kit, work: &WorkItem) -> El {
    let c = &k.c;
    let r = &s.item_review;
    let review = s.lead.review(&work.id);
    let state = review.map(|v| v.state);
    let tone = tone(k, state);
    let id = work.id.clone();
    let chip = row().px(6.0).h(18.0).radius(5.0).center_y().fill(tone.tint).child(text(state_word(state)).font(k.ty.small_medium).color(ink_on(k, tone.ink, tone.tint)));
    let title = match review.filter(|v| v.number.is_some()) {
        Some(v) => format!("#{} {}", v.number.unwrap_or(0), v.title),
        None => "No request yet".to_owned(),
    };
    let mut first = row()
        .key("item-title")
        .w_full()
        .gap(10.0)
        .center_y()
        .child(text(work.branch.clone()).font(k.ty.body_medium).color(c.text_base).truncate())
        .child(chip)
        .child(text(title).key("item-request").font(k.ty.ui).color(c.text_muted).truncate().grow(1.0).min_w(0.0));
    // The request's target and checks, approvals.
    let mut facts: Vec<String> = Vec::new();
    if let Some(v) = review.filter(|v| v.number.is_some()) {
        if !v.target.is_empty() {
            facts.push(format!("into {}", v.target));
        }
        if v.checks.state != CheckState::None || v.state != ReviewState::Merged {
            facts.push(v.checks.summary());
        }
        facts.push(match v.approval {
            Approval::Approved if v.approved_by.is_empty() => "approved".to_owned(),
            Approval::Approved => format!("approved by {}", v.approved_by.join(", ")),
            Approval::ChangesRequested => "changes requested".to_owned(),
            Approval::Needed => "waiting for an approval".to_owned(),
            Approval::Clear => "no approval needed".to_owned(),
        });
    }
    let go = Button::new("Go to worker").variant(ButtonVariant::Neutral).control_size(ControlSize::Small).on_press_tx(super::review::go(id.clone())).build(k).key("item-go");
    let browser = Button::new("Open request")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .disabled(review.is_none_or(|v| v.number.is_none()))
        .on_press_tx({
            let id = id.clone();
            move |s: &mut Rundr, tx: &mut Tx| s.run("review.request", json!({ "id": id }), tx)
        })
        .build(k)
        .key("item-open");
    let refresh = IconButton::new(&ic::OUTLINE_ROTATE_CLOCKWISE)
        .variant(IconButtonVariant::GhostMuted)
        .label("Refresh")
        .on_press_tx({
            let id = id.clone();
            move |s: &mut Rundr, tx: &mut Tx| {
                s.run("review.refresh", json!({ "id": id }), tx);
                s.load_item_review();
            }
        })
        .build(k)
        .key("item-refresh");
    let close = IconButton::new(&ic::XMARK_SMALL).variant(IconButtonVariant::GhostMuted).label("Close").on_press(|s: &mut Rundr| s.close_overlay()).build(k).key("item-close");
    let mut actions = row().key("item-actions").gap(6.0).center_y().child(go).child(browser);
    if state == Some(ReviewState::Ready) {
        let merging = s.lead.merging.contains(&id);
        actions = actions.child(
            Button::new(if merging { "Merging\u{2026}" } else { "Merge\u{2026}" })
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Small)
                .disabled(merging)
                .on_press_tx({
                    let id = id.clone();
                    move |s: &mut Rundr, tx: &mut Tx| s.run("review.merge", json!({ "id": id }), tx)
                })
                .build(k)
                .key("item-merge"),
        );
    }
    actions = actions.child(super::tip(refresh, "Refresh the change and the threads")).child(super::tip(close, "Close"));
    first = first.child(actions);

    let mut second = row().key("item-compared").w_full().gap(12.0).center_y();
    second = second.child(text(compared_line(s)).key("item-compared-text").font(k.ty.small).color(c.text_muted).truncate().grow(1.0).min_w(0.0));
    if !facts.is_empty() {
        second = second.child(text(facts.join(" \u{b7} ")).key("item-facts").font(k.ty.small).color(c.text_faint));
    }
    let mut head = col().key("item-head").w_full().px(16.0).py(10.0).gap(6.0).fill(c.surface_base).border_sides([0.0, 0.0, 0.0, 1.0], c.border_weak).child(first).child(second);
    if let Some(error) = s.lead.tracked.get(&work.id).and_then(|t| t.error.as_deref()) {
        head = head.child(text(format!("The request could not be read: {error}")).key("item-error").font(k.ty.small).color(ink_on(k, c.danger.fg, c.surface_base)).wrap());
    }
    head = head.child(threads_bar(s, k));
    if !r.omitted.is_empty() {
        head = head.child(text(omitted_text(&r.omitted)).key("item-omitted").font(k.ty.small).color(ink_on(k, c.warning.fg, c.surface_base)).wrap());
    }
    head
}

/// The files that are in the list with no patch, grouped by why: `2 too big (a, b), 1 unreadable (permission denied) (c)`.
fn omitted_text(omitted: &[Omitted]) -> String {
    let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
    for o in omitted {
        let why = o.reason.sentence();
        match groups.iter_mut().find(|g| g.0 == why) {
            Some(g) => g.1.push(&o.path),
            None => groups.push((why, vec![&o.path])),
        }
    }
    let parts: Vec<String> = groups
        .iter()
        .map(|(why, paths)| {
            let shown = paths.iter().take(3).copied().collect::<Vec<_>>().join(", ");
            let more = if paths.len() > 3 { format!(" and {} more", paths.len() - 3) } else { String::new() };
            format!("{} {why} ({shown}{more})", paths.len())
        })
        .collect();
    format!("Left out of the diff, still in the file list: {}.", parts.join("; "))
}

/// What was compared with what, or what is being done.
fn compared_line(s: &Rundr) -> String {
    let r = &s.item_review;
    match (&r.phase, &r.compared) {
        (Phase::Loading | Phase::Idle, _) => "Reading the change\u{2026}".to_owned(),
        (_, Some(c)) => format!("Compares {}", c.sentence()),
        (Phase::Missing(p), _) => format!("The worktree {p} is gone"),
        (Phase::Failed(_), _) => "Could not compare".to_owned(),
        _ => String::new(),
    }
}

/// The unresolved threads: how many, next and previous, the state of fetching them, and the ones that are on no line of the
/// diff (listed here, never dropped).
fn threads_bar(s: &Rundr, k: &Kit) -> El {
    let c = &k.c;
    let r = &s.item_review;
    let n = r.unresolved();
    let summary = match (&r.threads_phase, n) {
        (Threads::Loading | Threads::Idle, 0) => "Reading the review threads\u{2026}".to_owned(),
        (Threads::NoRequest, _) => "No request yet, so no review threads".to_owned(),
        (Threads::Failed(e), 0) => format!("The review threads could not be read: {e}"),
        (Threads::Failed(e), n) => format!("{n} unresolved (could not be refreshed: {e})"),
        (_, 0) => "No unresolved review threads".to_owned(),
        (_, 1) => "1 unresolved review thread".to_owned(),
        (_, n) => format!("{n} unresolved review threads"),
    };
    let failed = matches!(r.threads_phase, Threads::Failed(_));
    let ink = |own| ink_on(k, own, c.surface_base);
    let mut bar = row().key("threads-bar").w_full().gap(8.0).center_y().child(text(summary).key("threads-summary").font(k.ty.small).color(if failed { ink(c.danger.fg) } else if n > 0 { ink(c.warning.fg) } else { c.text_faint }));
    if !r.landed.is_empty() {
        let at = r.at_thread.map_or(String::new(), |i| format!("{} of {}", i + 1, r.landed.len()));
        let step = |forward: bool| {
            IconButton::new(if forward { &ic::CHEVRON_DOWN } else { &ic::ARROW_UP })
                .control_size(ControlSize::Small)
                .variant(IconButtonVariant::GhostMuted)
                .label(if forward { "Next thread" } else { "Previous thread" })
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.step_thread(forward, tx))
                .build(k)
                .key(if forward { "thread-next" } else { "thread-prev" })
        };
        bar = bar.child(super::tip(step(false), "Previous thread")).child(super::tip(step(true), "Next thread")).child(text(at).key("thread-at").font(k.ty.small).color(c.text_faint));
    }
    let bar = bar.child(el().grow(1.0));
    let mut out = col().key("threads").w_full().gap(4.0).child(bar);
    let listed = r.orphans.len() + r.summaries.len();
    if listed > 0 {
        out = out.child(text(format!("{listed} not on a line of this diff:")).key("orphans-title").font(k.ty.small).color(c.text_faint));
        let mut list = col().key("orphans").w_full().gap(2.0).max_h(112.0).scroll(rune::ScrollSpec { stick_bottom: false });
        for o in &r.orphans {
            list = list.child(orphan(s, k, format!("orphan-{}", o.thread), &r.threads[o.thread], o.why));
        }
        // A reviewer's own words with the changes they asked for: listed, and not among the counted threads.
        for (i, t) in r.summaries.iter().enumerate() {
            list = list.child(orphan(s, k, format!("summary-{i}"), t, Why::NoLine));
        }
        out = out.child(list);
    }
    out
}

fn orphan(s: &Rundr, k: &Kit, key: String, t: &Thread, why: Why) -> El {
    let c = &k.c;
    let place = match (&t.path, t.line) {
        (Some(p), Some(l)) => format!("{p}:{l}"),
        (Some(p), None) => p.clone(),
        (None, _) => "the review".to_owned(),
    };
    let first = t.notes.first().map(|n| format!("@{}: {}", n.author, n.body.trim().lines().next().unwrap_or(""))).unwrap_or_default();
    let path = t.path.clone().filter(|p| s.item_review.file_at(p).is_some_and(|f| f.diff.is_some()));
    let mut line = row().key(key).w_full().gap(8.0).h(22.0).center_y().px(4.0).radius(4.0).child(text(format!("{place}{}", why.note())).font(k.ty.small_medium).color(c.text_muted)).child(text(first).font(k.ty.small).color(c.text_faint).truncate().grow(1.0).min_w(0.0));
    if let Some(p) = path {
        line = line.hover(c.hover).role("button").on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.show_file(&p, tx));
    }
    super::tip(line, &t.notes.iter().map(|n| format!("@{}: {}", n.author, n.body.trim())).collect::<Vec<_>>().join("\n\n"))
}

// ---- the body ------------------------------------------------------------------------------

/// A state that has no diff to show: why, in the middle of the surface.
fn notice(s: &Rundr, k: &Kit, phase: &Phase) -> El {
    let c = &k.c;
    let (title, detail) = match phase {
        Phase::Idle | Phase::Loading => ("Reading the change\u{2026}".to_owned(), String::new()),
        Phase::Empty => ("Nothing changed".to_owned(), "The worktree is the same as its merge base: no commits and no edits on this branch yet.".to_owned()),
        Phase::Missing(path) => ("The worktree is gone".to_owned(), format!("{path} does not exist any more, so there is nothing to compare. The request, if it has one, is still shown above.")),
        Phase::Failed(why) => ("The change could not be read".to_owned(), why.clone()),
        Phase::Ready => (String::new(), String::new()),
    };
    let working = matches!(phase, Phase::Idle | Phase::Loading);
    let mut inner = col().key("item-notice").gap(6.0).items_center().child(text(title).key("item-notice-title").font(k.ty.ui_medium).color(c.text_base));
    if working {
        inner = inner.child(rune_kit::Spinner::new().size(16.0).color(c.icon_muted).build(k));
    }
    if !detail.is_empty() {
        inner = inner.child(text(detail).key("item-notice-detail").font(k.ty.small).color(c.text_muted).wrap().max_w(520.0));
    }
    let _ = s;
    col().key("item-body").w_full().grow(1.0).min_h(0.0).center().child(inner)
}

fn ready(s: &Rundr, k: &Kit) -> El {
    let c = &k.c;
    let r = &s.item_review;
    let (adds, dels) = r.files.iter().fold((0u32, 0u32), |(a, d), f| (a + f.added, d + f.removed));
    let files = match r.files.len() {
        1 => "1 file".to_owned(),
        n => format!("{n} files"),
    };
    let split = r.diff.mode() == DiffMode::Split;
    let modes = SegmentedControl::new(&["Unified", "Split"], Some(split as usize)).label("Diff layout").width(Some(150.0)).on_pick(|s: &mut Rundr, i, tx: &mut Tx| {
        tx.motion(rune::tok::motion::SNAPPY);
        s.set_review_split(i == 1);
    });
    let side_head = row()
        .key("files-head")
        .w_full()
        .h(36.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .child(text(files).key("files-count").font(k.ty.small_medium).color(c.text_muted))
        .child(text(format!("+{adds} \u{2212}{dels}")).key("files-changes").font(k.ty.small).color(c.text_faint));
    let added = c.success.fg;
    let danger = c.danger.fg;
    let warn = c.warning.fg;
    let muted = c.text_muted;
    let tree = Tree::new(|s: &Rundr| &s.item_review.tree, |s: &mut Rundr| &mut s.item_review.tree, rune_kit::FileNode::label)
        .name("Changed files")
        .row(move |n, row| {
            let mut item = TreeItem::file(n, row);
            if let Some(f) = n.data.as_ref() {
                item = item.changes(f.added, f.removed);
                match f.change {
                    Change::Added => item = item.badge("A").icon_color(added),
                    Change::Deleted => item = item.badge("D").icon_color(danger).label_color(muted),
                    Change::Renamed => item = item.badge("R"),
                    Change::Modified => {}
                }
                // Why a file shows no patch, in a word: it is never "too big" unless it is.
                if let Some(why) = f.left_out {
                    item = item.badge(why).label_color(muted);
                } else if f.binary {
                    item = item.badge("binary");
                } else if f.diff.is_none() {
                    item = item.badge("no patch").label_color(muted);
                }
                if f.threads > 0 {
                    item = item.dot(warn);
                }
            }
            item
        })
        .on_select(|s: &mut Rundr, path, tx: &mut Tx| {
            // A folder only opens; a file is shown.
            if s.item_review.file_at(path).is_some() {
                s.show_file(path, tx);
            }
        })
        .build(s, k)
        .key("item-tree")
        .grow(1.0)
        .min_h(0.0);
    let files_col = col().key("item-files").w(FILES_W).h_full().border_sides([0.0, 0.0, 1.0, 0.0], c.border_weak).fill(c.layer_01).child(side_head).child(tree);

    let kc = k.clone();
    let diff = DiffView::new(|s: &Rundr| &s.item_review.diff, |s: &mut Rundr| &mut s.item_review.diff)
        .key("item-diff")
        .fold_row(FoldRow::Summary)
        .annotation(move |s: &Rundr, a: &Annotation| thread_card(&kc, s, a))
        .on_comment(|s: &mut Rundr, lines, _| {
            s.item_review.diff.set_selection(Some(lines));
            s.item_review.sent = false;
            s.item_review.note.focused = true;
        })
        .on_select(|s: &mut Rundr, _, _| {
            s.item_review.sent = false;
        })
        .on_visible_file(|s: &mut Rundr, f| {
            if let Some(p) = s.item_review.path_of_diff(f).map(str::to_owned) {
                s.item_review.selected = Some(p.clone());
                s.item_review.tree.select(&p);
            }
        })
        .build(s, k);
    let toolbar = row()
        .key("diff-bar")
        .w_full()
        .h(36.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .fill(c.surface_base)
        .border_sides([0.0, 0.0, 0.0, 1.0], c.border_weak)
        .child(el().grow(1.0))
        .children(r.sent.then(|| text("Sent to the worker.").key("note-sent").font(k.ty.small).color(c.success.fg)))
        .child(text(if r.expandable { "Unchanged lines open with the arrows between hunks" } else { "A big change: unchanged lines between hunks are not kept" }).key("diff-hint").font(k.ty.small).color(c.text_faint))
        .child(modes.build(k).key("diff-mode"));
    let mut right = col().key("item-right").grow(1.0).min_w(0.0).h_full().child(toolbar).child(diff);
    if r.diff.selection().is_some() {
        right = right.child(composer(s, k));
    }
    col().key("item-body").w_full().grow(1.0).min_h(0.0).child(row().w_full().grow(1.0).min_h(0.0).child(files_col).child(right))
}

/// A review thread under its line: who said what, in Markdown. Read-only: nothing here replies or resolves.
fn thread_card(k: &Kit, s: &Rundr, a: &Annotation) -> El {
    let c = &k.c;
    let t = a.id.strip_prefix('t').and_then(|n| n.parse::<usize>().ok()).and_then(|i| s.item_review.threads.get(i));
    let Some(t) = t else { return el() };
    let mut card = col().key(format!("thread-{}", a.id)).w_full().padding(12.0).gap(8.0).radius(k.radius.md).fill(c.layer_01).border(1.0, c.border_weak);
    for (i, n) in t.notes.iter().enumerate() {
        card = card.child(
            col()
                .key(format!("note-{i}"))
                .gap(2.0)
                .child(row().gap(8.0).center_y().child(text(format!("@{}", n.author)).font(k.ty.ui_medium).color(c.text_base)).child(text(if i == 0 { "unresolved" } else { "reply" }).font(k.ty.small).color(if i == 0 { ink_on(k, c.warning.fg, c.layer_01) } else { c.text_faint })))
                .child(Markdown::new(n.body.clone()).build(k).key(format!("md-{}-{i}", a.id))),
        );
    }
    col().w_full().px(12.0).py(8.0).fill(c.bg_base).child(card)
}

// ---- send to the worker ----------------------------------------------------------------------

fn composer(s: &Rundr, k: &Kit) -> El {
    let c = &k.c;
    let r = &s.item_review;
    let Some(sel) = r.selection() else { return el() };
    let range = if sel.from == sel.to { format!("line {}", sel.from) } else { format!("lines {}\u{2013}{}", sel.from, sel.to) };
    let side = if sel.side == Side::Old { " (before the change)" } else { "" };
    let first: Vec<&str> = sel.text.lines().take(2).collect();
    let preview = first.join("  \u{23ce}  ");
    let running = s.reviewed_item().is_some_and(|w| s.agent_runs(&w.terminal));
    let input = TextInput::new(&r.note)
        .placeholder("A note for the worker: what to change here")
        .label("Note for the worker")
        .on_edit(|s: &mut Rundr| &mut s.item_review.note)
        .on_key(|_: &mut Rundr, _: &KeyEvent, _: &mut Tx| false)
        .on_submit(|s: &mut Rundr, _tx: &mut Tx| s.send_to_worker())
        .build(k)
        .key("note-input")
        .w_full();
    let send = Button::new(if r.sending { "Sending\u{2026}" } else { "Send to worker" })
        .variant(ButtonVariant::Contrast)
        .control_size(ControlSize::Small)
        .disabled(r.sending)
        .on_press(|s: &mut Rundr| s.send_to_worker())
        .build(k)
        .key("note-send");
    let cancel = Button::new("Cancel").variant(ButtonVariant::Ghost).control_size(ControlSize::Small).on_press(|s: &mut Rundr| s.item_review.diff.set_selection(None)).build(k).key("note-cancel");
    let mut col_ = col()
        .key("item-composer")
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(6.0)
        .fill(c.surface_base)
        .border_sides([0.0, 1.0, 0.0, 0.0], c.border_weak)
        .motion(k.motion.disclosure)
        .transition(Transition::opacity().springs(SpringPair::new(k.motion.control, k.motion.control)))
        .child(row().gap(8.0).center_y().child(text(format!("{} \u{b7} {range}{side}", sel.path)).key("note-where").font(k.ty.small_medium).color(c.text_base)).child(text(preview).font(k.ty.small).color(c.text_faint).truncate().grow(1.0).min_w(0.0)))
        .child(row().gap(8.0).center_y().child(row().grow(1.0).min_w(0.0).child(input)).child(send).child(cancel));
    if !running {
        col_ = col_.child(text("The worker's agent is not running (its terminal shows a shell): a note cannot be sent until it is.").key("note-not-running").font(k.ty.small).color(ink_on(k, c.warning.fg, c.surface_base)).wrap());
    }
    if let Some(e) = &r.send_error {
        col_ = col_.child(text(e.clone()).key("note-error").font(k.ty.small).color(ink_on(k, c.danger.fg, c.surface_base)).wrap());
    }
    col_
}

