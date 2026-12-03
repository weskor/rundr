//! What a drag draws, in OpenCode's way (`view/sidebar/tab_groups.rs`): the lifted tab follows the pointer, dimmed in its place; the target is a 2 pt
//! `interactive` line between two tabs, a ring and a wash (`ring_in` of the accent over its tint) on the tab or the space that would take it, and over a
//! pane the half it would take. All of it is on the window's layer, over what it points at, so nothing it points at is rebuilt: a pointer's own moves land at
//! once and a new target slides there on the control spring (`Tx::animated` in `drag_step`); a drop or an Escape removes it all with the state.
//!
//! The machine's rects and the pointer are in window points; the layer is in the window's layout points, which are those over the zoom.

use super::machine::{Indicator, Source, State};
use crate::state::Rundr;
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::style::UI_MED;
use rune::{Spring, el, icon, row, text};
use rune_kit::Kit;

pub fn overlay(s: &Rundr, k: &Kit, layer: &mut Vec<rune::El>) {
    let State::Dragging { source, at, grab, indicator, .. } = &s.drag.state else { return };
    let p = crate::theme::pal(k.dark);
    let zoom = s.settings.zoom.max(0.01);
    let lifted = lifted(s, k, p, source, [(at[0] - grab[0]) / zoom, (at[1] - grab[1]) / zoom], zoom);
    // A ring on a tab is drawn over the copy held on it (which has the tab's own size and so would hide it); the other targets are under it.
    if matches!(indicator, Some(Indicator::CombineTab { .. })) {
        layer.push(lifted);
        layer.extend(indicator.as_ref().map(|i| target(k, p, i, zoom)));
    } else {
        layer.extend(indicator.as_ref().map(|i| target(k, p, i, zoom)));
        layer.push(lifted);
    }
}

/// The ring and wash of a target (a tab, a space, a half of a pane), and the line of a place in the strip.
fn target(k: &Kit, p: &'static Pal, indicator: &Indicator, zoom: f32) -> rune::El {
    let wash = |key: &str, r: [f32; 4]| {
        el().key(key.to_owned()).absolute(r[0] / zoom, r[1] / zoom).size(r[2] / zoom, r[3] / zoom).radius(crate::tokens::radius::CONTROL).fill(p.accent.alpha(0.14)).box_shadow(Pal::ring_in(p.accent)).inert().a11y_hidden().motion(k.motion.control)
    };
    match indicator {
        Indicator::Line { x, y, h } => el().key("drag-line").absolute(x / zoom - 1.0, y / zoom).size(2.0, h / zoom).radius(crate::tokens::radius::round(2.0)).fill(p.interactive).inert().a11y_hidden().motion(k.motion.control),
        Indicator::CombineTab { rect, .. } => wash("drag-combine", *rect),
        Indicator::JoinSpace { rect, .. } => wash("drag-join", *rect),
        Indicator::Zone { rect, .. } => wash("drop-preview", *rect),
    }
}

/// The copy of the tab or of the pane's header that hangs from the pointer: the tab's own width and 28 pt, or a header's 24, on `layer2`, floating.
fn lifted(s: &Rundr, k: &Kit, p: &'static Pal, source: &Source, at: [f32; 2], zoom: f32) -> rune::El {
    let (key, title, icon_of, w, h) = match source {
        Source::Tab { tab, .. } => {
            let info = s.model.space_of(tab).and_then(|sp| crate::views::data::tab_infos(&s.model, sp, &s.live).into_iter().find(|i| i.id == *tab));
            let w = s.drag.rect(&format!("tab:{tab}")).map_or(160.0, |r| r[2] / zoom);
            ("drag-lifted-tab", info.as_ref().map_or_else(String::new, |i| i.name.clone()), info.and_then(|i| i.icon.map(|icon| (icon, i.tint))), w, 28.0)
        }
        Source::Pane { pane, .. } => {
            let (title, icon_of) = crate::views::main_area::pane_face(s, pane);
            let w = s.rects.get(&format!("{pane}#frame")).map_or(200.0, |r| r[2] / zoom).min(240.0);
            ("drag-lifted-pane", title, icon_of, w, 24.0)
        }
    };
    let mut chip = row().key(key).absolute(at[0], at[1]).size(w, h).px(10.0).gap(8.0).center_y().radius(crate::tokens::radius::CONTROL).fill(p.layer2).opacity(0.92).elevate(p.overlay).inert().a11y_hidden().motion(Spring::NONE);
    match icon_of {
        Some((name, tint)) => chip = chip.child(crate::views::program_icon(s, k, &name, tint, 14.0, p.icon_muted)),
        None => chip = chip.child(icon(&rune_theme_opencode::icons::EDIT, 14.0).color(p.icon_muted)),
    }
    chip.child(text(title).font(UI_MED).color(p.text).truncate().grow(1.0).min_w(0.0))
}
