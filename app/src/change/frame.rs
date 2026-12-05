//! The window of the Changes view: the card, its one 48 pt bar ([`super::header`]) and what is under it, which is Review ([`rundr_feature_review::review`]) or
//! the other modes' pages, or a state with nothing to read (loading, empty,
//! failed). OpenCode's pane is a fill with no border and a 10 pt corner on the window's own fill, 8 pt from the window's edge; its bar is 48 pt on the pane's fill,
//! with one hairline under it.

use rundr_feature_review::traits::*;
use super::ChangeView;
use rundr_change::{Load, Mode};
use crate::state::Rundr;
use opencode_ui::palette::Pal;

use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::Kit;
use rundr_ui::buttons::ghost_button;
use rundr_ui::empty::state;
use rundr_ui::tokens::border::line_end;

/// The view for the selected space: what the side panel holds under its strip (`side::view`). `layer` takes what floats over it. `k` is the app's kit, for what the kit still draws.
pub fn content(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = rundr_feature_review::pal(s);
    let space = s.change_front().unwrap_or_default().to_owned();
    let v = s.changes.get(&space);
    let working = match v {
        None => !s.change_is_remote(&space),
        Some(v) => v.mode != Mode::Overview && matches!(v.subject.load, Load::Loading),
    };
    let body = match v {
        // The change landed a moment after its skeleton showed: the skeleton stays out its hold (`rundr_ui::loading`).
        _ if rundr_ui::loading::held(&format!("change-load-{space}"), working) => loading(p),
        None if s.change_is_remote(&space) => state(p, "change-remote", "Changes are read on this computer only", "This space lives on another machine, where rundr cannot read its repository.", false, None),
        None => loading(p),
        Some(v) if v.mode == Mode::Overview => rundr_feature_overview::view::build(s, v, p, &space),
        Some(v) => match &v.subject.load {
            Load::Loading => loading(p),
            // The sentence says what to do; git's own line is under it, as it was written.
            Load::Failed(message) => rundr_ui::problem::Failed::<Rundr>::new("change-failed", "Can\u{2019}t read this change", "Try again in a moment. If it keeps failing, the line below says why.")
                .detail(&first_line(message))
                .fix("change-try-again", "Try again", |s: &mut Rundr, tx: &mut Tx| s.run("change.open", serde_json::Value::Null, tx))
                .build(k),
            Load::Empty => {
                let (title, detail) = if v.is_commit() {
                    ("No changes in this commit".to_owned(), "It changes no file against its first parent.".to_owned())
                } else if let Some(copy) = v.since_empty() {
                    copy
                } else if v.is_worktree() {
                    (rundr_change::uncommitted::CLEAN.to_owned(), "Nothing on disk differs from the last commit. Edits show here as they are made.".to_owned())
                } else {
                    rundr_change::words::empty_copy(v.subject.change.as_ref().and_then(|ch| ch.against.as_deref()))
                };
                // The one next action: choose what to compare against, or, from a commit's or the disk's empty view, go back to all the changes.
                let action = if v.on_range() {
                    v.has_picker().then(|| ghost_button(p, "change-compare", "Compare against\u{2026}").on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.commits", serde_json::Value::Null, tx)))
                } else {
                    Some(ghost_button(p, "change-all", "Show all changes").on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.commit", serde_json::json!({ "to": "all" }), tx)))
                };
                high(p, "change-empty", &title, &detail, action)
            }
            Load::Ready if v.mode == Mode::Walkthrough && !v.on_range() => rundr_feature_walkthrough::states::source::<Rundr>(v, p),
            Load::Ready if v.mode == Mode::Walkthrough => rundr_feature_walkthrough::walkview::build(s, v, p, &space),
            Load::Ready => rundr_feature_review::review::build(s, cx, k, v, &space),
        },
    };
    // Its width is the panel's: the breakpoints of the three modes are measured against it.
    let card_space = space.clone();
    let content = col()
        .key("change-card")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_layout_tx(move |s: &mut Rundr, r: [f32; 4], tx: &mut Tx| s.change_card_laid_out(&card_space, r[2], tx))
        .child(super::header::build(s, v, &space, layer))
        .child(body);
    if let Some(v) = v.filter(|v| v.ready_to_read() && v.mode == Mode::Review) {
        rundr_feature_review::pop::panels(s, v, k, layer);
    }
    if let Some(v) = v {
        // Asking the agent: the question's dialog, and the list of agents where a space has several.
        layer.extend(rundr_feature_review::askview::ask(s, v, p));
        layer.extend(rundr_feature_review::askview::agents(s, v, p));
        // The source control is Review's toolbar's; where there is none, "Compare against…" opens the same picker under the tabs.
        if v.mode != Mode::Review && s.changes.review.commits_pick.is_open() {
            rundr_feature_review::commitpick::popover_under(s, v, k, layer, "view-switch");
        }
        // The file jump (`space f`) is OpenCode's quick open, over whichever mode is in front.
        if s.changes.review.picker.is_open() {
            rundr_feature_review::filejump::palette(s, v, p, crate::views::dialogs::window(s), layer);
        }
    }
    content
}

/// The first line of what git said, cut at about a line's worth (`Failed::detail` shows one short line).
fn first_line(message: &str) -> String {
    let line = message.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    if line.chars().count() > 100 { format!("{}\u{2026}", line.chars().take(99).collect::<String>().trim_end()) } else { line.to_owned() }
}

/// A state with nothing to read, high in the pane as the empty card's content is (96 pt under the top), not at its centre: the title, a line under it and the one action.
fn high(p: &Pal, key: &'static str, title: &str, detail: &str, action: Option<El>) -> El {
    let mut card = col()
        .key(format!("{key}-card"))
        .w(282.0)
        .gap(4.0)
        .child(text(title.to_owned()).font(opencode_ui::style::UI_MED).color(p.text).key("state-title"))
        .child(text(detail.to_owned()).font(rundr_ui::tokens::ty::BODY).color(p.muted).wrap().key("state-detail"));
    if let Some(action) = action {
        card = card.child(el().h(12.0)).child(row().gap(8.0).child(action));
    }
    col().key(key).w_full().grow(1.0).min_h(0.0).items_center().pt(96.0).child(card)
}

/// The change is being read: the header stays (its ring turns), the tree's column is skeleton bars and the diff's is the card's own fill. No card in the middle, nothing to press (STUDY 4.10).
pub fn loading(p: &Pal) -> El {
    row()
        .key("change-loading")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .role("status")
        .label("Loading the change")
        .child(line_end(col().key("change-loading-tree").w(240.0).h_full().pt(8.0), p.border).child(rundr_ui::skeleton::list(p, "loading-rows", 7, 28.0, 10.0, false)))
        .child(el().key("change-loading-code").grow(1.0).h_full().fill(p.bg_base).a11y_hidden())
}

/// Whether the view the window shows right now is busy: the change is being read, or a walkthrough is being made.
pub fn busy(v: Option<&ChangeView>) -> bool {
    v.is_none_or(|v| matches!(v.subject.load, Load::Loading) || v.lesson.generation.running())
}
