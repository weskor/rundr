//! Review in the `next` view, OpenCode's anatomy: a 48 pt toolbar split into two columns that line up with what is under them, the file tree's
//! (the tree toggle, the source of the change, the change's `+N −M`) and the diff's (previous and next file, where the cursor is, the layout, and the
//! viewed toggle of the file being read), then the tree with its filter and the diff. Seven permanent controls, all icon buttons of one height; every
//! key is in a tooltip, nothing is printed under the diff.

use super::super::options::SPLIT_CRAMPED;
use super::super::tree::followed;
use super::super::ChangeView;
use super::frame::{BAR_H, BAR_PAD, CONTROL_H, icon_button};
use crate::settings::ChangeLayout;
use crate::state::Rundr;
use crate::views;
use opencode_ui::palette::Pal;
use opencode_ui::style::INSTANT;
use rune::{Color, Cx, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use rundr_explain::coverage::Tick;
use serde_json::json;

/// The tree's width when the person has not dragged it: OpenCode's.
pub const TREE_W: f32 = 240.0;

/// The width of the tree column, if it is drawn.
pub fn tree_width(s: &Rundr, v: &ChangeView, space: &str) -> Option<f32> {
    s.change_tree_width(v, space).map(|w| if (w - super::super::tree::DEFAULT_W).abs() < 0.5 { TREE_W } else { w })
}

/// Review: the toolbar over the tree and the diff.
/// What a faint link beside the index does when it is pressed.
type Press = Box<dyn Fn(&mut Rundr, &mut Tx)>;

pub fn build(s: &Rundr, _cx: &mut Cx<Rundr>, k: &Kit, v: &ChangeView, space: &str, layer: &mut Vec<El>) -> El {
    let p = super::pal(s);
    let tree_w = tree_width(s, v, space);
    let toolbar = toolbar(s, k, v, p, tree_w, layer);
    let mut body = row().key("chg-body").w_full().grow(1.0).min_h(0.0);
    if let Some(w) = tree_w {
        body = body.child(super::tree::column(s, v, p, w));
    }
    body = body.child(super::diff::column(s, v, space, p));
    col().key("chg-review").w_full().grow(1.0).min_h(0.0).child(toolbar).child(body)
}

/// The change's totals, `+7 −8`: 11 pt, in the colours of what they count.
fn totals(v: &ChangeView, p: &Pal) -> El {
    let (adds, dels) = v.diff.files().iter().fold((0, 0), |(a, d), f| (a + f.additions(), d + f.deletions()));
    let font = rune::TextStyle::new(11.0, 440.0).lh(16.0).tracking(0.05).features("'tnum' 1");
    row()
        .key("chg-totals")
        .gap(8.0)
        .center_y()
        .child(text(format!("+{adds}")).font(font).color(p.success).single_line().key("adds"))
        .child(text(format!("\u{2212}{dels}")).font(font).color(p.danger).single_line().key("dels"))
}

/// Two 40 pt halves in one 80 pt group of `layer1`; the half that is on is `bg_base`.
fn layout_group(s: &Rundr, v: &ChangeView, p: &Pal) -> El {
    let now = s.settings.change_layout;
    let cramped = v.split_wanted_but_cramped(ChangeLayout::Split);
    let half = |key: &'static str, glyph: &'static rune::Icon, label: &'static str, which: ChangeLayout, name: &'static str| {
        let on = now == which;
        let b = el()
            .key(key)
            .size(40.0, CONTROL_H)
            .radius(6.0)
            .center()
            .fill(if on { p.bg_base } else { Color::TRANSPARENT })
            .hover(if on { p.bg_base } else { p.hover })
            .hover_motion(INSTANT, INSTANT)
            .role("button")
            .label(label.to_owned())
            .help(if which == ChangeLayout::Split && cramped { format!("{label}. {SPLIT_CRAMPED}") } else { format!("{label} (space v)") })
            .child(icon(glyph, 16.0).color(if on { p.icon } else { p.icon_muted }))
            .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.option", json!({ "name": "layout", "value": name }), tx));
        super::super::view::leaves_keys(b)
    };
    row()
        .key("change-layout")
        .size(80.0, CONTROL_H)
        .radius(6.0)
        .fill(p.layer1)
        .role("group")
        .label("Layout")
        .child(half("layout-unified", &ic::UNIFIED, "Unified", ChangeLayout::Unified, "unified"))
        .child(half("layout-split", &ic::SPLIT, "Split", ChangeLayout::Split, "split"))
}

/// The 48 pt toolbar: the tree's column, then the diff's.
fn toolbar(s: &Rundr, k: &Kit, v: &ChangeView, p: &Pal, tree_w: Option<f32>, layer: &mut Vec<El>) -> El {
    let toggle = views::tip_keys(&s.keymap, icon_button(p, "change-tree-toggle", &opencode_ui::panel_chrome::FILETREE, "Toggle file tree", 36.0, tree_w.is_some()).on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.tree", serde_json::Value::Null, tx)), "Toggle file tree", Some("change.tree"));
    let mut left = row().key("chg-toolbar-tree").h(BAR_H).px(BAR_PAD).gap(8.0).center_y().child(toggle);
    if v.has_picker() {
        left = left.child(row().key("chg-source").shrink().min_w(0.0).child(super::super::commitpick::build(s, v, k, layer)));
    }
    left = left.child(row().key("space").grow(1.0).min_w(0.0).a11y_hidden()).child(totals(v, p));
    left = match tree_w {
        Some(w) => left.w(w),
        None => left.pr(8.0),
    };
    // The diff's column: where the cursor is, in files, and what is still to do.
    let at = followed(&v.rows, v.cursor, &v.visible);
    let files = v.diff.files().len();
    let viewed = (0..files).filter(|f| v.tick(*f) == Some(Tick::Viewed)).count();
    let open = v.all_ref().discuss.unresolved();
    let font = rune::TextStyle::new(11.0, 440.0).lh(16.0).features("'tnum' 1");
    let mut index = format!("{}/{files}", at.map_or(0, |f| f + 1));
    if viewed > 0 {
        index.push_str(&format!(" \u{b7} {viewed} viewed"));
    }
    let mut right = row().key("chg-toolbar-diff").grow(1.0).min_w(0.0).h(BAR_H).px(BAR_PAD).gap(8.0).center_y();
    let nav = |key: &'static str, glyph: &'static rune::Icon, label: &'static str, to: &'static str, keys: &'static str| icon_button(p, key, glyph, &format!("{label} ({keys})"), 36.0, false).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.run("change.move", json!({ "to": to }), tx));
    right = right.child(nav("file-prev", &ic::ARROW_LEFT, "Previous file", "prev-file", "[")).child(nav("file-next", &ic::ARROW_RIGHT, "Next file", "next-file", "]"));
    right = right.child(text(index).font(font).color(p.faint).single_line().key("chg-index"));
    // The counts that are to do something about sit beside the index, faint, and are buttons: "5 open" goes to the first thread that waits for an answer,
    // "2 notes" opens the notes of the change (also while it is open, with none).
    let link = |key: &'static str, words: String, tip: &'static str, on_press: Press| {
        let b = row().key(key).h(CONTROL_H).px(6.0).radius(6.0).center_y().hover(p.hover).hover_motion(INSTANT, INSTANT).role("button").label(words.clone()).help(tip.to_owned()).child(text(words).font(font).color(p.faint).single_line());
        super::super::view::leaves_keys(b.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| on_press(s, tx)))
    };
    if open > 0 {
        right = right.child(link("change-open-threads", format!("{open} open"), "Go to the first thread that waits for an answer (] d)", Box::new(|s, tx| s.run("change.discussion", json!({ "to": "unresolved" }), tx))));
    }
    let notes = v.listed_notes().len();
    if notes > 0 || matches!(v.panel, super::super::Panel::Notes { .. }) {
        let words = match notes {
            0 => "Notes".to_owned(),
            1 => "1 note".to_owned(),
            n => format!("{n} notes"),
        };
        right = right.child(link("change-notes-trigger", words, "Notes of the change (space n)", Box::new(|s, tx| s.run("change.notes", serde_json::Value::Null, tx))));
    }
    right = right.child(row().key("space").grow(1.0).min_w(0.0).a11y_hidden()).child(layout_group(s, v, p));
    // The viewed toggle of the file being read.
    if let Some(f) = at {
        let on = v.tick(f) == Some(Tick::Viewed);
        let allowed = v.tick_allowed(f);
        let b = el()
            .key("change-viewed")
            .size(36.0, CONTROL_H)
            .radius(6.0)
            .center()
            .fill(if on { p.success.alpha(0.18) } else { Color::TRANSPARENT })
            .hover(if on { p.success.alpha(0.28) } else { p.hover })
            .press(p.pressed)
            .hover_motion(INSTANT, INSTANT)
            .role("checkbox")
            .checked(on)
            .label(if on { "Viewed" } else { "Mark as viewed" })
            .help(if !allowed { "This file is not counted".to_owned() } else if on { "Viewed (M)".to_owned() } else { "Mark as viewed (M)".to_owned() })
            .child(icon(&ic::CHECK, 16.0).color(if on { p.success } else { p.icon }));
        let b = super::super::view::leaves_keys(b);
        right = right.child(if allowed { b.on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_tick(f, tx)) } else { b.opacity(0.5).inert() });
    }
    row().key("chg-toolbar").w_full().h(BAR_H).child(left).child(right)
}
