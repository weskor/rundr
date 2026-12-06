//! The mode switch of the Changes view's bar: Review, Walkthrough and Overview, in the three forms the bar gives it as the panel narrows (`rundr_change::bar::Id::Switch`): the
//! three tabs in words with their counts, the three tabs in words, and three icons in one group with a tooltip each (the keys `1`, `2` and `3` are in them). The anatomy is
//! OpenCode's tab: 28 tall, 6 pt corners, 10 pt of padding; the active one on `layer2` and in the medium weight, the others quiet; a count after a name is muted. The icon form is
//! a segmented control: a 96 pt `layer1` track, the half that is on in `layer2` (the other pairs of the bar light theirs in `bg_base`, which in a group of three would read as two disabled halves and a hole).
//!
//! Generic over the window's state: a press is `press(state, key, tx)`, with the key of the item (the mode's name).

use crate::buttons::{CONTROL_H, member};
use opencode_ui::palette::Pal;
use opencode_ui::style::{INSTANT, UI, UI_MED};
use rune::{Color, El, Icon, Tx, el, icon, row, text};

/// One of the modes.
pub struct Item {
    /// What a press names, and the element's key (`tab-<name>`).
    pub mode: &'static str,
    pub name: String,
    /// What follows the name when the bar has the room: `2/4`, `7`.
    pub count: Option<String>,
    pub glyph: &'static Icon,
    /// The tooltip, with the key: `Review (1)`.
    pub tip: &'static str,
    pub active: bool,
    pub enabled: bool,
}

/// The width of one icon half of the compact group.
const HALF_W: f32 = 32.0;
/// The width of the compact group.
pub fn compact_w(items: usize) -> f32 {
    HALF_W * items as f32
}

fn words(style: rune::TextStyle, w: &str) -> f32 {
    rune::text::measure(w, &[], style, None).0
}

/// How wide the switch is in each form: with counts, in words, as icons.
pub fn widths(items: &[Item]) -> [f32; 3] {
    let tab = |i: &Item, with_count: bool| {
        let mut w = 20.0 + words(if i.active { UI_MED } else { UI }, &i.name);
        if let (true, Some(c)) = (with_count, &i.count) {
            w += 8.0 + words(crate::tokens::ty::UI_TNUM, c);
        }
        w
    };
    let gaps = 8.0 * items.len().saturating_sub(1) as f32;
    [items.iter().map(|i| tab(i, true)).sum::<f32>() + gaps, items.iter().map(|i| tab(i, false)).sum::<f32>() + gaps, compact_w(items.len())]
}

/// The switch in form `form` (0 with counts, 1 in words, 2 as icons).
pub fn switch<S: 'static>(p: &Pal, items: Vec<Item>, form: u8, press: fn(&mut S, &'static str, &mut Tx)) -> El {
    if form >= 2 {
        let mut group = row().key("view-switch").h(CONTROL_H).radius(crate::tokens::radius::CONTROL).fill(p.layer1).box_shadow(crate::tokens::elevation::ring_out(p.border));
        for i in items {
            // The tab that is on never looks disabled, whatever its state: its words are `text` (its icon `icon`).
            let ink = if i.active { p.icon } else if !i.enabled { p.faint } else { p.icon_muted };
            let half = el()
                .key(format!("tab-{}", i.mode))
                .size(HALF_W, CONTROL_H)
                .radius(crate::tokens::radius::CONTROL)
                .center()
                .fill(if i.active { p.bg_base } else { Color::TRANSPARENT })
                .box_shadow(crate::tokens::elevation::ring_out(if i.active { p.q.border_strong } else { Color::TRANSPARENT }))
                .hover(if i.active { p.bg_base } else { p.hover })
                .press(p.pressed)
                .hover_motion(INSTANT, INSTANT)
                .role("tab")
                .label(i.name.clone())
                .help(i.tip)
                .focus_selected(i.active)
                .child(icon(i.glyph, 16.0).color(ink));
            group = group.child(button(half, &i, press, p));
        }
        return crate::roving::toolbar(group, "View");
    }
    let mut tabs = row().key("view-switch").gap(8.0).center_y();
    for i in items {
        let ink = if i.active { p.text } else if !i.enabled { p.faint } else { p.muted };
        let mut t = row()
            .key(format!("tab-{}", i.mode))
            .h(CONTROL_H)
            .px(10.0)
            .gap(8.0)
            .center_y()
            .radius(crate::tokens::radius::CONTROL)
            .fill(if i.active { p.layer2 } else { Color::TRANSPARENT })
            .hover(if i.active { p.layer2 } else { p.hover })
            .press(p.pressed)
            .hover_motion(INSTANT, INSTANT)
            .role("tab")
            .label(i.name.clone())
            .help(i.tip)
            .focus_selected(i.active)
            .child(text(i.name.clone()).font(if i.active { UI_MED } else { UI }).color(ink).single_line().key("name"));
        if let (0, Some(count)) = (form, i.count.clone()) {
            t = t.child(text(count).font(crate::tokens::ty::UI_TNUM).color(p.muted).single_line().key("count"));
        }
        tabs = tabs.child(button(t, &i, press, p));
    }
    crate::roving::toolbar(tabs, "View")
}

/// A tab that can be pressed (or one that cannot: the faint ink, and its tooltip says why).
fn button<S: 'static>(tab: El, item: &Item, press: fn(&mut S, &'static str, &mut Tx), p: &Pal) -> El {
    if !item.enabled {
        return tab.inert();
    }
    let mode = item.mode;
    member(tab.on_press_tx(move |s: &mut S, tx: &mut Tx| press(s, mode, tx)), p)
}
