//! The window of the `next` view: the card, its 48 pt header ([`super::header`]) and what is under it, which is Review ([`super::review`]) or
//! the classic content of the other modes (drawn unchanged under the new header for now), or a state with nothing to read (loading, empty,
//! failed). OpenCode's pane is a fill with no border and a 10 pt corner on the window's own fill, 8 pt from the window's edge; its header and
//! toolbar are 48 pt on the pane's fill, with one hairline under the header.

use super::super::{ChangeView, Load, Mode};
use crate::state::Rundr;
use opencode_ui::palette::Pal;
use opencode_ui::style::{INSTANT, UI, UI_MED};
use rune::{Cx, El, Tx, col, el, row, text};
use rune_kit::Kit;

/// The pane's corner and its distance from the window's edge.
pub const CARD_RADIUS: f32 = 10.0;
pub const INSET: f32 = 8.0;
/// A bar (the header, the toolbar, the tree's head), a row of a list, and a control.
pub const BAR_H: f32 = opencode_ui::panel_chrome::BAR_H;
pub const ROW_H: f32 = opencode_ui::panel_chrome::ROW_H;
pub const CONTROL_H: f32 = 28.0;
/// A bar's inset.
pub const BAR_PAD: f32 = 12.0;

const LOADING: &str = "Reading the commits ahead of the branch it merges into.";

/// The view for the selected space, in place of the panes. `layer` takes what floats over it. `k` is the app's kit, for the classic content of the
/// modes `next` has not drawn anew.
pub fn build(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = super::pal(s);
    let space = s.change_front().unwrap_or_default().to_owned();
    let v = s.changes.get(&space);
    let body = match v {
        None if s.change_is_remote(&space) => state(p, "change-remote", "Changes are read on this computer only", "This space lives on another machine, where rundr cannot read its repository.", false, None),
        None => state(p, "change-loading", "Loading the change\u{2026}", LOADING, true, None),
        Some(v) if v.mode == Mode::Overview => super::super::overview_view::build(s, v, k, &space, layer),
        Some(v) => match &v.load {
            Load::Loading => state(p, "change-loading", "Loading the change\u{2026}", LOADING, true, None),
            Load::Failed(message) => {
                let again = text_button(p, "change-try-again", "Try again", true).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.open", serde_json::Value::Null, tx));
                state(p, "change-failed", "Can\u{2019}t read this change", message, false, Some(again))
            }
            Load::Empty => {
                let (title, detail) = if v.is_commit() {
                    ("No changes in this commit".to_owned(), "It changes no file against its first parent.".to_owned())
                } else if v.is_worktree() {
                    (super::super::uncommitted::CLEAN.to_owned(), "Nothing on disk differs from the last commit. Edits show here as they are made.".to_owned())
                } else {
                    super::super::view::empty_copy(v.change.as_ref().and_then(|ch| ch.against.as_deref()))
                };
                let compare = (v.on_range() && v.has_picker()).then(|| text_button(p, "change-compare", "Compare against\u{2026}", false).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.commits", serde_json::Value::Null, tx)));
                state(p, "change-empty", &title, &detail, false, compare)
            }
            Load::Ready if v.mode == Mode::Walkthrough && !v.on_range() => super::super::commitpick::walkthrough_card(v, k),
            Load::Ready if v.mode == Mode::Walkthrough => super::super::player::build(s, v, k, &space),
            Load::Ready => super::review::build(s, cx, k, v, &space, layer),
        },
    };
    let card_space = space.clone();
    let mut card = col()
        .key("change-card")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(CARD_RADIUS)
        .clip_rounded(CARD_RADIUS)
        .fill(p.bg_base)
        .on_layout_tx(move |s: &mut Rundr, r: [f32; 4], tx: &mut Tx| s.change_card_laid_out(&card_space, r[2], tx));
    card = card.child(super::header::build(s, v, k, &space, layer)).child(el().key("change-rule").w_full().h(1.0).fill(p.border_muted).a11y_hidden()).child(body);
    if let Some(v) = v.filter(|v| v.ready_to_read() && v.mode == Mode::Review) {
        card = card.children(super::super::askview::bar(s, v, k));
        super::pop::panels(s, v, k, layer);
    }
    if let Some(v) = v.filter(|v| v.walk_ready()) {
        card = card.children(super::super::askview::bar(s, v, k));
    }
    if let Some(v) = v {
        super::super::askview::picker(s, v, k, layer);
        // The source control is Review's toolbar's; where there is none, "Compare against…" opens the same picker under the tabs.
        if v.mode != Mode::Review && s.change_commits.is_open() {
            super::super::commitpick::popover_under(s, v, k, layer, "tab-overview");
        }
    }
    col().key("change").grow(1.0).w_full().min_w(0.0).min_h(0.0).pr(INSET).pb(INSET).fill(p.bg_deep).child(card)
}

/// A state with nothing to read: a title and a line under it, sitting high in the pane, and what can be done about it. OpenCode's empties: 13/530,
/// then 13/440 in the muted ink, at most 282 wide, with 160 under them.
pub fn state(p: &Pal, key: &'static str, title: &str, detail: &str, busy: bool, action: Option<El>) -> El {
    let mut card = col()
        .key(format!("{key}-card"))
        .w(STATE_W)
        .gap(4.0)
        .child(text(title.to_owned()).font(UI_MED).color(p.text).key("state-title"))
        .child(text(detail.to_owned()).font(UI.lh(20.0)).color(p.muted).wrap().key("state-detail"));
    if busy {
        card = card.child(el().h(8.0)).child(opencode_ui::style::activity_ring(p));
    }
    if let Some(action) = action {
        card = card.child(el().h(12.0)).child(row().gap(8.0).child(action));
    }
    col().key(key).w_full().grow(1.0).min_h(0.0).items_center().justify_center().pb(160.0).child(card)
}

/// The width of a state's text: OpenCode's empty states hold theirs to 282.
const STATE_W: f32 = 282.0;

/// A 28 pt text button: the one filled `primary`, or a ghost one. Its press is the caller's; it does not take the keyboard.
pub fn text_button(p: &Pal, key: &'static str, label: &str, primary: bool) -> El {
    let b = row().key(key).h(CONTROL_H).px(11.0).radius(6.0).center().role("button").label(label.to_owned());
    let b = if primary {
        b.fill(p.interactive).hover(p.interactive).child(text(label.to_owned()).font(UI_MED).color(p.on_fill))
    } else {
        b.fill(p.layer2).hover(p.layer3).child(text(label.to_owned()).font(UI_MED).color(p.text))
    };
    super::super::view::leaves_keys(b.hover_motion(INSTANT, INSTANT))
}

/// A ghost icon button of OpenCode's anatomy: `w`×28, 6 pt corners, no fill until hovered, `layer2` while it is on.
pub fn icon_button(p: &Pal, key: &'static str, glyph: &'static rune::Icon, label: &str, w: f32, on: bool) -> El {
    let b = el()
        .key(key)
        .size(w, CONTROL_H)
        .radius(6.0)
        .center()
        .fill(if on { p.layer2 } else { rune::Color::TRANSPARENT })
        .hover(if on { p.layer2 } else { p.hover })
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .child(rune::icon(glyph, 16.0).color(p.icon));
    super::super::view::leaves_keys(b)
}

/// Whether the view the window shows right now is busy: the change is being read, or a walkthrough is being made.
pub fn busy(v: Option<&ChangeView>) -> bool {
    v.is_none_or(|v| matches!(v.load, Load::Loading) || v.generation.running())
}
