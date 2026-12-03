//! The window of the Changes view: the card, its 48 pt header ([`super::header`]) and what is under it, which is Review ([`super::review`]) or
//! the other modes' pages, or a state with nothing to read (loading, empty,
//! failed). OpenCode's pane is a fill with no border and a 10 pt corner on the window's own fill, 8 pt from the window's edge; its header and
//! toolbar are 48 pt on the pane's fill, with one hairline under the header.

use super::ext::*;
use super::ChangeView;
use rundr_change::{Load, Mode};
use crate::state::Rundr;
use opencode_ui::palette::Pal;

use rune::{Cx, El, Tx, col, el, row};
use rune_kit::Kit;
use rundr_ui::buttons::{ghost_button, text_button};
use rundr_ui::card;
use rundr_ui::empty::state;
use rundr_ui::tokens::border;

/// A bar (the header, the toolbar, the tree's head), a row of a list, and a control.
pub const BAR_H: f32 = opencode_ui::panel_chrome::BAR_H;
pub const ROW_H: f32 = opencode_ui::panel_chrome::ROW_H;
/// A bar's inset.
pub const BAR_PAD: f32 = 12.0;


/// The view for the selected space, in place of the panes. `layer` takes what floats over it. `k` is the app's kit, for what the kit still draws.
pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = super::pal(s);
    let space = s.change_front().unwrap_or_default().to_owned();
    let v = s.changes.get(&space);
    let body = match v {
        None if s.change_is_remote(&space) => state(p, "change-remote", "Changes are read on this computer only", "This space lives on another machine, where rundr cannot read its repository.", false, None),
        None => loading(p),
        Some(v) if v.mode == Mode::Overview => rundr_feature_overview::view::build(s, v, p, &space),
        Some(v) => match &v.subject.load {
            Load::Loading => loading(p),
            Load::Failed(message) => {
                let again = text_button(p, "change-try-again", "Try again", true).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.open", serde_json::Value::Null, tx));
                state(p, "change-failed", "Can\u{2019}t read this change", message, false, Some(again))
            }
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
                state(p, "change-empty", &title, &detail, false, action)
            }
            Load::Ready if v.mode == Mode::Walkthrough && !v.on_range() => super::states::source(v, p),
            Load::Ready if v.mode == Mode::Walkthrough => super::walkview::build(s, v, p, &space, layer),
            Load::Ready => super::review::build(s, cx, k, v, &space, layer),
        },
    };
    let card_space = space.clone();
    let mut card = card::raised(p)
        .key("change-card")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_layout_tx(move |s: &mut Rundr, r: [f32; 4], tx: &mut Tx| s.change_card_laid_out(&card_space, r[2], tx));
    let inner = card::clipped(col()).child(super::header::build(s, v, &space, layer)).child(border::rule_h(p.border).key("change-rule")).child(body);
    card = card.child(inner);
    if let Some(v) = v.filter(|v| v.ready_to_read() && v.mode == Mode::Review) {
        super::pop::panels(s, v, k, layer);
    }
    if let Some(v) = v {
        // Asking the agent: the question's dialog, and the list of agents where a space has several.
        layer.extend(super::dialogs::ask(s, v, p));
        layer.extend(super::dialogs::agents(s, v, p));
        // The source control is Review's toolbar's; where there is none, "Compare against…" opens the same picker under the tabs.
        if v.mode != Mode::Review && s.changes.commits_pick.is_open() {
            super::commitpick::popover_under(s, v, k, layer, "tab-overview");
        }
        // The file jump (`space f`) is OpenCode's quick open, over whichever mode is in front.
        if s.changes.picker.is_open() {
            super::filejump::palette(s, v, p, super::dialogs::window(s), layer);
        }
    }
    card::area("change", p).child(card)
}

/// The change is being read: the header stays (its ring turns), the tree's column says `Loading…` in 12 muted at 10 in and 8 down, and the diff's is the empty
/// code ground. No card in the middle, nothing to press (STUDY 4.10).
pub fn loading(p: &Pal) -> El {
    row()
        .key("change-loading")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .role("status")
        .label("Loading the change")
        .child(col().key("change-loading-tree").w(240.0).h_full().pt(8.0).child(rundr_ui::skeleton::list(p, "loading-rows", 7, 28.0, 10.0, true)))
        .child(el().key("change-loading-rule").w(0.5).h_full().fill(p.border).a11y_hidden())
        .child(el().key("change-loading-code").grow(1.0).h_full().fill(p.code_bg).a11y_hidden())
}

/// Whether the view the window shows right now is busy: the change is being read, or a walkthrough is being made.
pub fn busy(v: Option<&ChangeView>) -> bool {
    v.is_none_or(|v| matches!(v.subject.load, Load::Loading) || v.lesson.generation.running())
}
