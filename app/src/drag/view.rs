//! What a drag draws, in OpenCode's way (`view/sidebar/tab_groups.rs`) and the tokens' words: the lifted tab, row or header follows the pointer, `floating` and a touch larger
//! (`scale(1.03)`), dimmed in its place; the target is a 2 pt `interactive` line between two tabs or two rows, a ring and a wash (`ring_in` of the accent over its tint) on the tab or
//! the space that would take it, and over a pane the half it would take. All of it is on the window's layer, over what it points at, so nothing it points at is rebuilt: a pointer's own
//! moves land at once and a new target slides there on the control spring (`Tx::animated` in `drag_step`); a drop or an Escape removes it all with the state.
//!
//! The machine's rects and the pointer are in window points; the layer is in the window's layout points, which are those over the zoom.

use super::machine::{Indicator, Source, State};
use crate::state::Rundr;
use rune::{Spring, col, el, icon, row, text};
use rune_kit::Kit;
use rundr_ui::tokens::{self, elevation::Elevated as _, radius, space, ty};

/// How much larger the lifted copy is than what it was lifted from.
const LIFT: f32 = 1.03;

pub fn overlay(s: &Rundr, k: &Kit, layer: &mut Vec<rune::El>) {
    let State::Dragging { source, at, grab, indicator, .. } = &s.drag.state else { return };
    let zoom = s.settings.zoom.max(0.01);
    let lifted = lifted(s, k, source, [(at[0] - grab[0]) / zoom, (at[1] - grab[1]) / zoom]);
    // A ring on a tab and a line (where a tab or a space lands) are drawn over the copy held on them (it has the tab's or row's own size and so would hide them); the washes are under it.
    if matches!(indicator, Some(Indicator::CombineTab { .. } | Indicator::Line { .. } | Indicator::RowLine { .. })) {
        layer.push(lifted);
        layer.extend(indicator.as_ref().map(|i| target(k, i, zoom)));
    } else {
        layer.extend(indicator.as_ref().map(|i| target(k, i, zoom)));
        layer.push(lifted);
    }
}

/// The ring and wash of a target (a tab, a space, a half of a pane), and the line of a place in the strip or in a list.
fn target(k: &Kit, indicator: &Indicator, zoom: f32) -> rune::El {
    let c = tokens::colors(k.dark);
    let wash = |key: &str, r: [f32; 4]| {
        el().key(key.to_owned()).absolute(r[0] / zoom, r[1] / zoom).size(r[2] / zoom, r[3] / zoom).radius(radius::CONTROL).fill(c.accent.alpha(0.14)).box_shadow(tokens::elevation::ring_in(c.accent)).inert().a11y_hidden().motion(k.motion.control)
    };
    match indicator {
        Indicator::Line { x, y, h } => el().key("drag-line").absolute(x / zoom - 1.0, y / zoom).size(space::S1, h / zoom).radius(radius::round(space::S1)).fill(c.focus).inert().a11y_hidden().motion(k.motion.control),
        Indicator::RowLine { x, y, w } => el().key("drag-row-line").absolute(x / zoom, y / zoom - 1.0).size(w / zoom, space::S1).radius(radius::round(space::S1)).fill(c.focus).inert().a11y_hidden().motion(k.motion.control),
        Indicator::CombineTab { rect, .. } => wash("drag-combine", *rect),
        Indicator::JoinSpace { rect, .. } | Indicator::JoinFolder { rect, .. } => wash("drag-join", *rect),
        Indicator::Zone { rect, .. } => wash("drop-preview", *rect),
    }
}

/// The copy of the tab, the space's row or the pane's header that hangs from the pointer: its own width and height (a tab's 28, a row's 28, a header's 24), `layer2`, floating.
fn lifted(s: &Rundr, k: &Kit, source: &Source, at: [f32; 2]) -> rune::El {
    let p = rundr_ui::theme::pal(k.dark);
    let c = tokens::colors(k.dark);
    let (key, title, icon_of, w, h) = match source {
        Source::Tab { tab, .. } => {
            let info = s.model.space_of(tab).and_then(|sp| rundr_shell::view_data::tab_infos(&s.model, sp, &s.known.live).into_iter().find(|i| i.id == *tab));
            let w = s.drag.rect(&format!("tab:{tab}")).map_or(160.0, |r| r[2] / s.settings.zoom.max(0.01));
            ("drag-lifted-tab", info.as_ref().map_or_else(String::new, |i| i.name.clone()), info.and_then(|i| i.icon.map(|icon| (icon, i.tint))), w, space::H_CONTROL)
        }
        Source::Pane { pane, .. } => {
            let (title, icon_of) = crate::views::main_area::pane_face(s, pane);
            let w = s.panes.rects.get(&format!("{pane}#frame")).map_or(200.0, |r| r[2] / s.settings.zoom.max(0.01)).min(240.0);
            ("drag-lifted-pane", title, icon_of, w, space::H_SMALL)
        }
        Source::Space { space: id } => return lifted_space(s, k, id, at),
        Source::Folder { folder } => {
            let w = s.drag.rect(&format!("folder:{folder}")).map_or(200.0, |r| r[2] / s.settings.zoom.max(0.01));
            ("drag-lifted-folder", s.ui.folders.get(folder).map_or_else(String::new, |f| f.name.clone()), None, w, space::H_SMALL)
        }
    };
    let mut chip = row().key(key).absolute(at[0], at[1]).size(w, h).px(space::S4).gap(space::S4).center_y().radius(radius::CONTROL).fill(c.layer2).scale(LIFT).floating(p).inert().a11y_hidden().motion(Spring::NONE);
    match icon_of {
        Some((name, tint)) => chip = chip.child(crate::views::program_icon(s, k, &name, tint, space::ICON_ROW, c.icon_muted)),
        None => chip = chip.child(icon(if matches!(source, Source::Folder { .. }) { &rune_theme_opencode::icons::FOLDER } else { &rune_theme_opencode::icons::EDIT }, space::ICON_ROW).color(c.icon_muted)),
    }
    chip.child(text(title).font(ty::UI_MED).color(c.text).truncate_fade().grow(1.0).min_w(0.0))
}

/// The copy of a space's row: one card holding its name and, under it, the worktrees nested under it, which follow it where it goes.
fn lifted_space(s: &Rundr, k: &Kit, id: &str, at: [f32; 2]) -> rune::El {
    let p = rundr_ui::theme::pal(k.dark);
    let c = tokens::colors(k.dark);
    let w = s.drag.rect(&format!("space:{id}")).map_or(200.0, |r| r[2] / s.settings.zoom.max(0.01));
    let names: Vec<String> = s.space_block(id).iter().map(|i| s.model.space(i).map_or_else(String::new, |sp| s.model.space_name(sp, &s.home()))).collect();
    let mut card = col().key("drag-lifted-space").absolute(at[0], at[1]).size(w, space::H_CONTROL * names.len() as f32).radius(radius::CONTROL).fill(c.layer2).scale(LIFT).floating(p).inert().a11y_hidden().motion(Spring::NONE);
    for (n, name) in names.into_iter().enumerate() {
        let line = row().w_full().h(space::H_CONTROL).px(space::S4).gap(space::S4).center_y();
        let line = if n > 0 { line.child(el().size(space::INDENT, 1.0)) } else { line };
        card = card.child(line.child(text(name).font(ty::UI_MED).color(c.text).truncate_fade().grow(1.0).min_w(0.0)));
    }
    card
}
